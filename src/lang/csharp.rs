//! C# symbols, parsed with tree-sitter.
//!
//! Addressable: types (class, struct, interface, record, enum, delegate),
//! their methods, constructors (`Type.Type`), properties, fields and events
//! (one symbol per declarator), and enum members. Nested types need their
//! enclosing types; a namespace may be omitted or given in full. Operators,
//! indexers, destructors and local functions are not addressable.

use std::ops::Range;

use anyhow::{Context, anyhow};
use tree_sitter::{Node, Parser};

use super::{Language, Symbol, SymbolIndex, SymbolKind};

pub struct CSharp;

impl Language for CSharp {
    fn name(&self) -> &'static str {
        "C#"
    }

    fn extensions(&self) -> &'static [&'static str] {
        &["cs"]
    }

    fn index(&self, source: &str) -> anyhow::Result<SymbolIndex> {
        let mut parser = Parser::new();
        parser
            .set_language(&tree_sitter_c_sharp::LANGUAGE.into())
            .context("cannot load the C# grammar")?;
        let tree = parser
            .parse(source, None)
            .ok_or_else(|| anyhow!("cannot parse C#"))?;
        let mut indexer = Indexer {
            source,
            index: SymbolIndex::default(),
        };
        indexer.container(tree.root_node(), None, &[]);
        indexer.comments(tree.root_node());
        Ok(indexer.index)
    }
}

struct Indexer<'s> {
    source: &'s str,
    index: SymbolIndex,
}

impl Indexer<'_> {
    /// Indexes the declarations directly in `node` (a compilation unit,
    /// namespace or type body), inside `namespace` and enclosing `types`.
    fn container(&mut self, node: Node, namespace: Option<&str>, types: &[String]) {
        // A file-scoped namespace applies to the declarations after it.
        let mut scoped: Option<String> = None;
        for child in named_children(node) {
            let namespace = scoped.as_deref().or(namespace);
            match child.kind() {
                "namespace_declaration" => {
                    let inner = self.qualify(namespace, child);
                    if let Some(body) = child.child_by_field_name("body") {
                        self.container(body, inner.as_deref(), types);
                    }
                }
                "file_scoped_namespace_declaration" => scoped = self.qualify(namespace, child),
                "class_declaration"
                | "struct_declaration"
                | "interface_declaration"
                | "record_declaration"
                | "enum_declaration" => {
                    let Some(name) = self.name(child) else {
                        continue;
                    };
                    let mut path = types.to_vec();
                    path.push(name.to_owned());
                    let body = child.child_by_field_name("body");
                    self.add(namespace, &path, SymbolKind::Type, child, body);
                    self.primary_constructor(namespace, &path, child, body);
                    if let Some(body) = body {
                        self.container(body, namespace, &path);
                    }
                }
                // `extension_declaration` (C# 14 extension blocks) is
                // intentionally not indexed yet: its members extend another
                // type, and how docs should address them is undecided.
                "delegate_declaration" => {
                    self.member(namespace, types, SymbolKind::Type, child, None);
                }
                // Members only exist inside a type.
                _ if types.is_empty() && !is_transparent(child) => {}
                "enum_member_declaration" => {
                    self.member(namespace, types, SymbolKind::EnumMember, child, None);
                }
                "method_declaration" => {
                    let body = child.child_by_field_name("body");
                    self.member(namespace, types, SymbolKind::Method, child, body);
                }
                "constructor_declaration" => {
                    let body = child.child_by_field_name("body");
                    self.member(namespace, types, SymbolKind::Constructor, child, body);
                }
                "property_declaration" => {
                    let body = child.child_by_field_name("accessors").or_else(|| {
                        child
                            .child_by_field_name("value")
                            .filter(|v| v.kind() == "arrow_expression_clause")
                    });
                    self.member(namespace, types, SymbolKind::Property, child, body);
                }
                "event_declaration" => {
                    let body = child.child_by_field_name("accessors");
                    self.member(namespace, types, SymbolKind::Event, child, body);
                }
                "field_declaration" | "event_field_declaration" => {
                    let kind = if child.kind() == "field_declaration" {
                        SymbolKind::Field
                    } else {
                        SymbolKind::Event
                    };
                    self.declarators(namespace, types, kind, child);
                }
                // Recovered syntax errors and preprocessor blocks can hold
                // declarations of this same container.
                _ if is_transparent(child) => self.container(child, namespace, types),
                _ => {}
            }
        }
    }

    /// For a type declared with a parameter list (a record's positional
    /// parameters, or a C# 12 class or struct primary constructor): a
    /// `Type.Type` constructor spanning the type's header. A record's
    /// parameters are also properties, `Type.Param`; a class's or struct's are
    /// not members.
    fn primary_constructor(
        &mut self,
        namespace: Option<&str>,
        path: &[String],
        decl: Node,
        body: Option<Node>,
    ) {
        let Some(parameters) = named_children(decl).find(|n| n.kind() == "parameter_list") else {
            return;
        };
        let header = self.signature(decl, body);
        let mut ctor = path.to_vec();
        ctor.push(path.last().cloned().unwrap_or_default());
        self.push(
            namespace,
            &ctor,
            SymbolKind::Constructor,
            header.clone(),
            header,
            None,
        );
        if decl.kind() != "record_declaration" {
            return;
        }
        for parameter in named_children(parameters).filter(|n| n.kind() == "parameter") {
            if let Some(name) = self.name(parameter) {
                let mut property = path.to_vec();
                property.push(name.to_owned());
                let span = parameter.byte_range();
                self.push(
                    namespace,
                    &property,
                    SymbolKind::Property,
                    span.clone(),
                    span,
                    None,
                );
            }
        }
    }

    /// One symbol per variable declarator of a field or event field; each
    /// covers the whole declaration.
    fn declarators(
        &mut self,
        namespace: Option<&str>,
        types: &[String],
        kind: SymbolKind,
        decl: Node,
    ) {
        for variables in named_children(decl).filter(|n| n.kind() == "variable_declaration") {
            for declarator in
                named_children(variables).filter(|n| n.kind() == "variable_declarator")
            {
                if let Some(name) = self.name(declarator) {
                    let mut path = types.to_vec();
                    path.push(name.to_owned());
                    self.add(namespace, &path, kind, decl, None);
                }
            }
        }
    }

    /// A named declaration inside `types`.
    fn member(
        &mut self,
        namespace: Option<&str>,
        types: &[String],
        kind: SymbolKind,
        decl: Node,
        body: Option<Node>,
    ) {
        if let Some(name) = self.name(decl) {
            let mut path = types.to_vec();
            path.push(name.to_owned());
            self.add(namespace, &path, kind, decl, body);
        }
    }

    /// A symbol for the declaration `decl` with optional `body`.
    fn add(
        &mut self,
        namespace: Option<&str>,
        path: &[String],
        kind: SymbolKind,
        decl: Node,
        body: Option<Node>,
    ) {
        let signature = self.signature(decl, body);
        let body = body.map(|b| b.byte_range());
        self.push(namespace, path, kind, decl.byte_range(), signature, body);
    }

    fn push(
        &mut self,
        namespace: Option<&str>,
        path: &[String],
        kind: SymbolKind,
        span: Range<usize>,
        signature: Range<usize>,
        body: Option<Range<usize>>,
    ) {
        let path = path.join(".");
        let mut paths = vec![path.clone()];
        if let Some(namespace) = namespace {
            paths.push(format!("{namespace}.{path}"));
        }
        self.index.symbols.push(Symbol {
            paths,
            kind,
            span,
            signature,
            body,
        });
    }

    /// `decl` up to its body (trailing whitespace trimmed), or all of it.
    fn signature(&self, decl: Node, body: Option<Node>) -> Range<usize> {
        let span = decl.byte_range();
        match body {
            Some(body) => span.start..self.trim_end(span.start..body.start_byte()),
            None => span,
        }
    }

    /// Records every comment in the tree.
    fn comments(&mut self, node: Node) {
        if node.kind() == "comment" {
            self.index.comments.push(node.byte_range());
            return;
        }
        let mut cursor = node.walk();
        for child in node.children(&mut cursor) {
            self.comments(child);
        }
    }

    /// `namespace` extended with a namespace declaration's dotted name.
    fn qualify(&self, namespace: Option<&str>, decl: Node) -> Option<String> {
        let name = decl.child_by_field_name("name")?;
        let name: String = self
            .text(name.byte_range())
            .chars()
            .filter(|c| !c.is_whitespace())
            .collect();
        Some(match namespace {
            Some(outer) => format!("{outer}.{name}"),
            None => name,
        })
    }

    fn name(&self, decl: Node) -> Option<&str> {
        let name = decl.child_by_field_name("name")?;
        (name.kind() == "identifier" && !name.is_missing()).then(|| self.text(name.byte_range()))
    }

    fn text(&self, range: Range<usize>) -> &str {
        &self.source[range]
    }

    /// The end of `range` with trailing whitespace removed.
    fn trim_end(&self, range: Range<usize>) -> usize {
        range.start + self.text(range).trim_end().len()
    }
}

fn named_children(node: Node) -> impl Iterator<Item = Node> {
    let mut cursor = node.walk();
    let children: Vec<Node> = node.named_children(&mut cursor).collect();
    children.into_iter()
}

/// Nodes whose children belong to the enclosing container.
fn is_transparent(node: Node) -> bool {
    node.is_error() || node.kind().starts_with("preproc_")
}
