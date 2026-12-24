use super::*;

fn parse(wat: &str) -> Vec<u8> {
    wat::parse_str(wat).unwrap()
}

#[test]
fn preview1_derivation_is_inspectable_and_does_not_execute() {
    let input = parse(
        r#"(module
        (import "wasi_snapshot_preview1" "proc_exit" (func $exit (param i32)))
        (memory (export "memory") 1)
        (func (export "_start") i32.const 1 call $exit unreachable)
    )"#,
    );
    let artifact = Artifact::inspect(&input).unwrap();
    assert_eq!(artifact.original(), input);
    assert_ne!(artifact.bytes(), input);
    assert_eq!(artifact.role(), Role::Command02);
    let identity = artifact.identity();
    assert_eq!(identity.original, Hash::sha256(&input));
    assert_eq!(identity.component, Hash::sha256(artifact.bytes()));
    let adapter = identity.adapter.as_ref().unwrap();
    assert_eq!(
        adapter.digest,
        Hash::sha256(
            wasi_preview1_component_adapter_provider::WASI_SNAPSHOT_PREVIEW1_COMMAND_ADAPTER
        )
    );
    assert!(
        artifact
            .exports()
            .contains(&format!("wasi:cli/run@{}", adapter.version))
    );
    assert!(
        artifact
            .imports()
            .iter()
            .any(|name| name.starts_with("wasi:cli/exit@"))
    );
    let supplied = Artifact::inspect(artifact.bytes()).unwrap();
    assert_eq!(supplied.role(), artifact.role());
    assert_eq!(supplied.identity().component, identity.component);
    assert_ne!(supplied.identity(), identity);
    assert!(supplied.identity().adapter.is_none());
}

#[test]
fn refuses_non_commands_even_with_preview1_names() {
    for (module, function, signature, entry) in [
        (
            "wasi_snapshot_preview1",
            "proc_exit",
            "(param i32)",
            r#"(func (export "_initialize"))"#,
        ),
        (
            "wasi_snapshot_preview1",
            "proc_exit",
            "(param i32)",
            r#"(func (export "_start") (param i32))"#,
        ),
        (
            "wasi_snapshot_preview1",
            "proc_exit",
            "",
            r#"(func (export "_start"))"#,
        ),
        (
            "wasi_snapshot_preview1",
            "fd_made_up",
            "",
            r#"(func (export "_start"))"#,
        ),
        (
            "env",
            "proc_exit",
            "(param i32)",
            r#"(func (export "_start"))"#,
        ),
    ] {
        let input = parse(&format!(
            r#"(module
            (import "{module}" "{function}" (func {signature}))
            (memory (export "memory") 1) {entry})"#
        ));
        assert!(
            Artifact::inspect(&input).is_err(),
            "{module}.{function} {signature} {entry}"
        );
    }
    assert!(Artifact::inspect(&parse(r#"(module (func (export "_start")))"#)).is_err());
}

#[test]
fn malformed_input_never_becomes_an_inspectable_library() {
    assert!(Artifact::inspect(b"not wasm").is_err());
    let mut input = parse(r#"(component (import "foo" (instance)))"#);
    input.pop();
    assert!(Artifact::inspect(&input).is_err());
}

// Intentionally empty instances: these are discovery hints, not linkage tests.
fn component(imports: &str, export: &str) -> Vec<u8> {
    parse(&format!(
        r#"(component {imports}
        (component $empty)
        (instance $instance (instantiate $empty))
        (export "{export}" (instance $instance)))"#
    ))
}

#[test]
fn role_hints_are_versioned_and_distinguish_forwarding_from_serving() {
    for (export, role) in [
        ("wasi:cli/run@0.2.1", Role::Command02),
        ("wasi:cli/run@0.3.0", Role::Command03),
        ("wasi:http/incoming-handler@0.2.8", Role::Service02),
        ("wasi:http/handler@0.3.0", Role::Service03),
        ("wasi:cli/run@0.3.0-rc.1", Role::Other),
        ("wasi:cli/run@0.30.0", Role::Other),
        ("wasi:cli/run", Role::Other),
        ("example:cli/run@0.3.0", Role::Other),
    ] {
        let bytes = component("", export);
        let artifact = Artifact::inspect(&bytes).unwrap();
        assert_eq!(artifact.role(), role, "{export}");
        assert_eq!(artifact.exports(), &[export.to_string()]);
        assert_eq!(artifact.bytes(), bytes);
    }
    let handler = "wasi:http/handler@0.3.0";
    let bytes = component(r#"(import "wasi:http/handler@0.3.0" (instance))"#, handler);
    let artifact = Artifact::inspect(&bytes).unwrap();
    assert_eq!(artifact.imports(), &[handler.to_string()]);
    assert_eq!(artifact.role(), Role::Middleware03);
}

#[test]
fn dual_version_commands_are_unambiguous_but_other_combinations_are_not() {
    for (a, b, expected) in [
        ("cli/run@0.2.0", "cli/run@0.3.2", Role::Command03),
        ("cli/run@0.3.2", "cli/run@0.2.0", Role::Command03),
        ("cli/run@0.2.0", "http/handler@0.3.0", Role::Other),
    ] {
        let bytes = parse(&format!(
            r#"(component (instance $i)
            (export "wasi:{a}" (instance $i))
            (export "wasi:{b}" (instance $i)))"#
        ));
        assert_eq!(Artifact::inspect(&bytes).unwrap().role(), expected);
    }
}

#[test]
fn an_ambiguous_component_is_entered_only_as_selected() {
    let exporting = |names: &[&str]| {
        let exports: String = names
            .iter()
            .map(|name| format!(r#"(export "wasi:{name}" (instance $i))"#))
            .collect();
        Artifact::inspect(&parse(&format!("(component (instance $i) {exports})"))).unwrap()
    };
    let names = ["cli/run@0.2.0", "cli/run@0.3.2", "http/handler@0.3.2"];
    let artifact = exporting(&names);
    assert_eq!(artifact.role(), Role::Other);
    assert_eq!(artifact.roles(), [Role::Command03, Role::Service03]);
    let (command, service) = (artifact.clone().as_command(), artifact.clone().as_service());
    assert_eq!(command.role(), Role::Command03);
    assert_eq!(service.role(), Role::Service03);
    assert_eq!(command.bytes(), service.bytes());
    assert_ne!(command.identity(), service.identity());
    assert_eq!(service.identity_under(HashFn::Blake3).role, Role::Service03);

    let command = exporting(&names[..2]);
    assert_eq!(command.as_service().role(), Role::Command03);
    let two = exporting(&["http/incoming-handler@0.2.0", "http/handler@0.3.0"]);
    assert_eq!(two.as_service().role(), Role::Other);
}

#[test]
fn nested_contracts_do_not_become_the_outer_world() {
    let bytes = parse(
        r#"(component
        (component
            (import "unrelated" (instance))
            (component $empty)
            (instance $i (instantiate $empty))
            (export "wasi:cli/run@0.3.0" (instance $i)))
        (import "visible" (instance)))"#,
    );
    let artifact = Artifact::inspect(&bytes).unwrap();
    assert_eq!(artifact.role(), Role::Other);
    assert_eq!(artifact.imports(), &["visible".to_string()]);
    assert!(artifact.exports().is_empty());
}

#[test]
fn wit_exposes_typed_parameters_and_reports_unrepresentable_boundaries() {
    let bytes = parse(
        r#"(component
        (import "capture" (func (param "page" string) (result u64)))
        (import "example:demo/files@1.0.0" (instance
            (export "size" (func (param "path" string) (result u32))))))"#,
    );
    let wit = Artifact::inspect(&bytes).unwrap().wit().unwrap();
    assert!(wit.contains("capture: func(page: string) -> u64"), "{wit}");
    assert!(wit.contains("size: func(path: string) -> u32"), "{wit}");

    let unsupported = parse(r#"(component (import "inner" (component)))"#);
    let artifact = Artifact::inspect(&unsupported).unwrap();
    assert_eq!(artifact.imports(), &["inner".to_string()]);
    assert!(artifact.wit().unwrap_err().to_string().contains("WIT"));
}

#[test]
fn invalid_utf8_and_oversize_are_rejected_before_admission() {
    let mut bytes = parse(r#"(component (import "foo" (instance)))"#);
    let offset = bytes.windows(3).position(|w| w == b"foo").unwrap();
    bytes[offset] = 0xff;
    assert!(Artifact::inspect(&bytes).is_err());

    let oversized = vec![0; MAX_COMPONENT_BYTES + 1];
    assert!(
        Artifact::inspect(&oversized)
            .unwrap_err()
            .to_string()
            .contains("exceeds")
    );
    assert!(check_size(&oversized, "Adapted component").is_err());
}
