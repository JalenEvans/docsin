//! C# code references: `[x](File.cs#Type.Member)`.

use std::fs;
use std::path::Path;

use assert_cmd::Command;

fn docsin(cwd: &Path, args: &[&str]) -> (Option<i32>, String, String) {
    let out = Command::new(env!("CARGO_BIN_EXE_docsin"))
        .current_dir(cwd)
        .args(args)
        .output()
        .expect("failed to run docsin");
    (
        out.status.code(),
        String::from_utf8(out.stdout).expect("stdout is not UTF-8"),
        String::from_utf8_lossy(&out.stderr).into_owned(),
    )
}

fn write(root: &Path, rel: &str, content: &str) {
    let path = root.join(rel);
    fs::create_dir_all(path.parent().unwrap()).unwrap();
    fs::write(path, content).unwrap();
}

#[track_caller]
fn assert_check(cwd: &Path, args: &[&str], expected: &[String]) {
    let mut full = vec!["check"];
    full.extend_from_slice(args);
    let (code, stdout, stderr) = docsin(cwd, &full);
    let want: String = expected.iter().map(|line| format!("{line}\n")).collect();
    assert_eq!(stdout, want, "args {args:?}, stderr: {stderr}");
    assert_eq!(
        code,
        Some(i32::from(!expected.is_empty())),
        "args {args:?}, stderr: {stderr}"
    );
}

fn missing_symbol(line: usize, fragment: &str, path: &str) -> String {
    format!("a.md:{line}:1: missing-symbol symbol `{fragment}` not found in `{path}`")
}

/// Writes `Svc.cs`, and an `a.md` with one code reference per line (the
/// resolving ones first). Only the unresolved ones may be reported.
#[track_caller]
fn assert_symbols(cs: &str, resolving: &[&str], unresolved: &[&str]) {
    let dir = tempfile::tempdir().unwrap();
    write(dir.path(), "Svc.cs", cs);
    let mut doc = String::new();
    for fragment in resolving.iter().chain(unresolved) {
        doc.push_str(&format!("[l](Svc.cs#{fragment})\n"));
    }
    write(dir.path(), "a.md", &doc);
    let expected: Vec<String> = unresolved
        .iter()
        .enumerate()
        .map(|(i, fragment)| missing_symbol(resolving.len() + i + 1, fragment, "Svc.cs"))
        .collect();
    assert_check(dir.path(), &[], &expected);
}

// --- type declarations ---

#[test]
fn every_type_kind_is_addressable_by_name() {
    assert_symbols(
        r"public class C {}
public struct S {}
public interface I {}
public record R(int X);
public record class RC {}
public record struct RS(int X);
public readonly record struct RRS(int X);
public enum E { A, B = 2 }
public delegate void D(int x);
",
        &["C", "S", "I", "R", "RC", "RS", "RRS", "E", "D"],
        &["Missing", "E.Missing"],
    );
}

#[test]
fn enum_members_are_addressable() {
    assert_symbols(
        "public enum Status { Active, Inactive = 5 }\n",
        &["Status", "Status.Active", "Status.Inactive"],
        &["Status.Deleted", "Active"],
    );
}

// --- members ---

#[test]
fn class_members_are_addressable() {
    assert_symbols(
        r"public class Svc {
    public void M() {}
    public int P { get; set; } = 1;
    public int Q => 2;
    public int F;
    public event System.EventHandler Ev;
    public T Get<T>() => default;
    public int Expr() => 1;
}
",
        &[
            "Svc", "Svc.M", "Svc.P", "Svc.Q", "Svc.F", "Svc.Ev", "Svc.Get", "Svc.Expr",
        ],
        &["Svc.Nope", "Nope.M", "M"],
    );
}

#[test]
fn struct_interface_and_record_members_are_addressable() {
    assert_symbols(
        r"public struct St { public int X; public void Run() {} }
public interface IThing { void Do(); int Prop { get; } event System.EventHandler Changed; }
public record Rec { public int Z { get; init; } public void Go() {} }
public record struct RecS { public int W; }
",
        &[
            "St.X",
            "St.Run",
            "IThing.Do",
            "IThing.Prop",
            "IThing.Changed",
            "Rec.Z",
            "Rec.Go",
            "RecS.W",
        ],
        &["St.Go", "IThing.Run", "Rec.W", "RecS.Z"],
    );
}

#[test]
fn constructors_are_referenced_as_type_dot_type() {
    assert_symbols(
        "public class Svc { public Svc() {} public Svc(int x) : this() {} }\npublic struct P { public P(int x) {} }\n",
        &["Svc.Svc", "P.P"],
        &["Svc.New", "P.Svc"],
    );
}

#[test]
fn each_declarator_of_a_field_is_a_symbol() {
    assert_symbols(
        "public class Svc {\n    public static readonly int G = 3, H = 4;\n    int a, b = 2, c;\n}\n",
        &["Svc.G", "Svc.H", "Svc.a", "Svc.b", "Svc.c"],
        &["Svc.d", "Svc.a,"],
    );
}

#[test]
fn overloads_resolve_when_any_overload_exists() {
    assert_symbols(
        "public class Svc {\n    public void M() {}\n    public void M(int x) {}\n    public string M(string s) => s;\n}\n",
        &["Svc.M"],
        &["Svc.M2"],
    );
}

// --- nesting, namespaces, generics ---

#[test]
fn nested_types_need_their_enclosing_path() {
    assert_symbols(
        r"public class Outer {
    public class Inner {
        public void Method() {}
        public enum K { Z }
    }
    public struct Sn { public int V; }
}
",
        &[
            "Outer",
            "Outer.Inner",
            "Outer.Inner.Method",
            "Outer.Inner.K",
            "Outer.Inner.K.Z",
            "Outer.Sn.V",
        ],
        &["Inner", "Inner.Method", "Outer.Method"],
    );
}

#[test]
fn block_namespaces_are_omitted_or_qualified() {
    assert_symbols(
        r"namespace Shop.Orders
{
    public class OrderService { public void Submit() {} }
}
",
        &[
            "OrderService",
            "OrderService.Submit",
            "Shop.Orders.OrderService",
            "Shop.Orders.OrderService.Submit",
        ],
        &[
            "Orders.Shop.OrderService",
            "Other.Orders.OrderService.Submit",
        ],
    );
}

#[test]
fn file_scoped_namespaces_are_omitted_or_qualified() {
    assert_symbols(
        "namespace Shop.Orders;\n\npublic class OrderService { public void Submit() {} }\n",
        &["OrderService.Submit", "Shop.Orders.OrderService.Submit"],
        &["Shop.OrderService.Submit.X", "Orders.Shop.OrderService"],
    );
}

#[test]
fn nested_namespace_blocks_compose() {
    assert_symbols(
        r"namespace A
{
    namespace B
    {
        public class C { public void M() {} }
    }
}
",
        &["C", "C.M", "A.B.C", "A.B.C.M"],
        &["B.A.C"],
    );
}

#[test]
fn generic_types_are_referenced_without_type_parameters() {
    assert_symbols(
        r"public class Repository<T> where T : class {
    public T Get(int id) => default;
    public void Add<U>(U u) {}
}
public interface IRepo<T> { void Save(T item); }
public struct Pair<A, B> { public A First; }
public record Box<T>(T Value) { public void Open() {} }
",
        &[
            "Repository",
            "Repository.Get",
            "Repository.Add",
            "IRepo",
            "IRepo.Save",
            "Pair.First",
            "Box",
            "Box.Open",
        ],
        &["Repository.Nope", "IRepo.Get"],
    );
}

// --- matching rules ---

#[test]
fn matching_is_case_sensitive() {
    assert_symbols(
        "public class Svc { public void Submit() {} }\n",
        &["Svc.Submit"],
        &["svc.Submit", "Svc.submit", "SVC"],
    );
}

#[test]
fn comments_and_strings_do_not_create_symbols() {
    assert_symbols(
        r#"public class Real {
    // class Fake1 { void Ghost() {} }
    /* class Fake2 {} */
    /// <summary>class Fake3 {}</summary>
    string s = "class Fake4 {}";
    string v = @"class Fake5 { void G() {} }";
    string i = $"class Fake7 {{}}";
    string r = """
        class Fake6 {}
        """;
    public void Real2() {}
}
"#,
        &["Real", "Real.Real2", "Real.s"],
        &[
            "Fake1",
            "Fake2",
            "Fake3",
            "Fake4",
            "Fake5",
            "Fake6",
            "Fake7",
            "Real.Ghost",
            "Real.G",
        ],
    );
}

#[test]
fn only_the_linked_file_provides_symbols() {
    let dir = tempfile::tempdir().unwrap();
    write(
        dir.path(),
        "Part.cs",
        "public partial class P { void A() {} }\n",
    );
    write(
        dir.path(),
        "Other.cs",
        "public partial class P { void B() {} }\n",
    );
    write(
        dir.path(),
        "a.md",
        "[a](Part.cs#P.A)\n[b](Part.cs#P.B)\n[c](Other.cs#P.B)\n",
    );
    assert_check(dir.path(), &[], &[missing_symbol(2, "P.B", "Part.cs")]);
}

#[test]
fn a_syntax_error_elsewhere_does_not_hide_valid_symbols() {
    assert_symbols(
        r"public class Good1 { public void Fine() {} }

public class Broken {
    void Bad() { int = = ; }
}

public class Good2 { public void Fine() {} }
",
        &["Good1.Fine", "Good2.Fine"],
        &["Good1.Nope"],
    );
}

// --- the `?body` suffix ---

#[test]
fn body_suffix_resolves_like_the_plain_reference() {
    let dir = tempfile::tempdir().unwrap();
    write(
        dir.path(),
        "Svc.cs",
        "public class Svc { public void M() {} }\n",
    );
    write(
        dir.path(),
        "a.md",
        "[ok](Svc.cs#Svc.M?body)\n[type](Svc.cs#Svc?body)\n",
    );
    assert_check(dir.path(), &[], &[]);
    write(dir.path(), "a.md", "[bad](Svc.cs#Svc.Nope?body)\n");
    let (code, stdout, stderr) = docsin(dir.path(), &["check"]);
    assert_eq!(code, Some(1), "stderr: {stderr}");
    let lines: Vec<&str> = stdout.lines().collect();
    assert_eq!(lines.len(), 1, "{stdout}");
    assert!(
        lines[0].starts_with("a.md:1:1: missing-symbol "),
        "{}",
        lines[0]
    );
    assert!(lines[0].contains("Svc.Nope"), "{}", lines[0]);
}

// --- targets and other extensions ---

#[test]
fn missing_target_takes_precedence_over_missing_symbol() {
    let dir = tempfile::tempdir().unwrap();
    write(dir.path(), "a.md", "[x](gone.cs#Svc.M)\n");
    assert_check(
        dir.path(),
        &[],
        &["a.md:1:1: missing-target link target `gone.cs#Svc.M` does not exist".to_owned()],
    );
}

#[test]
fn cs_links_without_a_fragment_only_need_to_exist() {
    let dir = tempfile::tempdir().unwrap();
    write(dir.path(), "Svc.cs", "not even valid C# {{{\n");
    write(
        dir.path(),
        "a.md",
        "[a](Svc.cs)\n[b](Svc.cs#)\n[c](gone.cs)\n",
    );
    assert_check(
        dir.path(),
        &[],
        &["a.md:3:1: missing-target link target `gone.cs` does not exist".to_owned()],
    );
}

#[test]
fn fragments_on_other_non_markdown_files_are_ignored() {
    let dir = tempfile::tempdir().unwrap();
    write(dir.path(), "app.ts", "export class Foo {}\n");
    write(dir.path(), "notes.txt", "Foo\n");
    write(
        dir.path(),
        "a.md",
        "[a](app.ts#Nope)\n[b](notes.txt#Nope)\n[c](app.ts#Foo)\n",
    );
    assert_check(dir.path(), &[], &[]);
}

#[test]
fn symbol_paths_are_shown_cwd_relative_and_resolve_across_directories() {
    let dir = tempfile::tempdir().unwrap();
    write(
        dir.path(),
        "src/Svc.cs",
        "public class Svc { public void M() {} }\n",
    );
    write(
        dir.path(),
        "docs/a.md",
        "[ok](../src/Svc.cs#Svc.M)\n[bad](../src/Svc.cs#Svc.X)\n",
    );
    let (code, stdout, stderr) = docsin(dir.path(), &["check"]);
    assert_eq!(code, Some(1), "stderr: {stderr}");
    assert_eq!(
        stdout,
        "docs/a.md:2:1: missing-symbol symbol `Svc.X` not found in `src/Svc.cs`\n"
    );
}

// --- sorting and formats ---

#[test]
fn symbol_findings_interleave_with_other_findings_in_sort_order() {
    let dir = tempfile::tempdir().unwrap();
    write(dir.path(), "Svc.cs", "public class Svc {}\n");
    write(
        dir.path(),
        "a.md",
        "[a](gone)\n[b](Svc.cs#Svc.X)\n[c](#nope)\n",
    );
    assert_check(
        dir.path(),
        &[],
        &[
            "a.md:1:1: missing-target link target `gone` does not exist".to_owned(),
            missing_symbol(2, "Svc.X", "Svc.cs"),
            "a.md:3:1: missing-anchor anchor `#nope` not found in `a.md`".to_owned(),
        ],
    );
}

#[test]
fn symbol_findings_appear_in_json_output_with_exit_1() {
    let dir = tempfile::tempdir().unwrap();
    write(dir.path(), "Svc.cs", "public class Svc {}\n");
    write(dir.path(), "a.md", "[b](Svc.cs#Svc.X)\n");
    let (code, stdout, stderr) = docsin(dir.path(), &["check", "--format", "json"]);
    assert_eq!(code, Some(1), "stderr: {stderr}");
    assert!(stdout.contains("\"missing-symbol\""), "{stdout}");
    assert!(
        stdout.contains("symbol `Svc.X` not found in `Svc.cs`"),
        "{stdout}"
    );
}

// --- primary constructors ---

#[test]
fn positional_record_parameters_are_members() {
    assert_symbols(
        "public record Point(int X, int Y);\n",
        &["Point", "Point.X", "Point.Y", "Point.Point"],
        &["Point.Z"],
    );
}

#[test]
fn positional_record_struct_parameters_and_body_members_resolve() {
    assert_symbols(
        "public record struct Pair(string A, string B) { public int Sum() => 0; }\n",
        &["Pair.A", "Pair.B", "Pair.Pair", "Pair.Sum"],
        &["Pair.C"],
    );
}

#[test]
fn positional_record_parameters_resolve_with_a_namespace_qualifier() {
    assert_symbols(
        "namespace Shop;\n\npublic record Point(int X, int Y);\n",
        &["Shop.Point.X", "Point.X"],
        &["Shop.Point.Z"],
    );
}

#[test]
fn class_primary_constructor_parameters_are_not_members() {
    assert_symbols(
        "public class Svc(ILogger log) { public void M() {} }\n",
        &["Svc", "Svc.Svc", "Svc.M"],
        &["Svc.log"],
    );
}
