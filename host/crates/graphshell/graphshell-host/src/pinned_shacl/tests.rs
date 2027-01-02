use incipit_session::{IncipitSession, IncipitSessions};
use std::time::SystemTime;

use crate::MereSessions;
use kernel::graph::apply::GraphDelta;
use mere::ContextCache;
use mere::acquire::page_claims::{KEPT_PAGE_CLAIMS_FACET, interpret};
use mere::model::resource::ResourceNode;
use muniment::MemoryBackend;
use oxrdf::Triple;
use pandect::Author;

use super::*;

#[test]
fn report_keeps_its_evidence_and_stale_actions_fail_after_a_durable_edit() {
    pollster::block_on(async {
        let backend = MemoryBackend::new();
        let sessions = MereSessions::new(backend.clone());
        let author = Author::user();
        let manifest = sessions.mint(author.clone(), None).await.unwrap();
        let mut session = sessions.open(manifest.session_id).await.unwrap();
        let source = NamedNode::new_unchecked("urn:fixture:kept-capture");
        let other = NamedNode::new_unchecked("urn:fixture:other-capture");
        let page = "https://example.test/field-notes";
        let seen = r##"{"@id":"#river","https://example.test/seen":"yes"}"##;
        let required = r##"{"@id":"#river","https://example.test/required":"yes"}"##;
        let initial = interpret(&ContextCache::new(), page, [(5, seen), (6, "{")]);
        let replacement = interpret(&ContextCache::new(), page, [(11, required)]);
        let now = SystemTime::now();
        session
            .admit_page_claims(author.clone(), &other, &replacement, now)
            .await
            .unwrap();
        let missing = session.pin(session.journal().live_cursor()).unwrap();
        let shapes = required_property_shapes();
        assert!(matches!(
            PinnedValidation::validate(missing, &source, &shapes),
            Err(PinnedValidationError::MissingSource)
        ));
        let stored = session
            .admit_page_claims(author.clone(), &source, &initial, now)
            .await
            .unwrap();
        let pin = session.pin(session.journal().live_cursor()).unwrap();
        let historic = session.pin(session.journal().live_cursor()).unwrap();
        let displayed = PinnedValidation::validate(pin, &source, &shapes).unwrap();
        let reopened = GraphSession::open(backend.clone(), manifest.session_id)
            .await
            .unwrap();
        require_current_revision(displayed.revision(), &reopened).unwrap();

        let mut wrong_digest = displayed.revision().clone();
        wrong_digest.digest = "different digest at the same cursor".into();
        assert!(matches!(
            require_current_revision(&wrong_digest, &reopened),
            Err(PinnedValidationError::Stale { .. })
        ));

        let resource_id = ResourceNode::for_term(source.as_str()).id();
        let mut record = session.graph().resource_record(resource_id).unwrap();
        let replacement = KeptPageClaims::new(source.clone(), &replacement);
        record
            .facets
            .iter_mut()
            .find(|facet| facet.facet == KEPT_PAGE_CLAIMS_FACET)
            .unwrap()
            .value_json = replacement.facet_value().to_string();
        session
            .apply_deltas(
                author,
                vec![GraphDelta::ReplaySetResourceRecordById {
                    resource_id,
                    record: Some(record),
                }],
            )
            .await
            .unwrap();
        let reopen = GraphSession::open(backend, manifest.session_id)
            .await
            .unwrap();
        let updated_pin = reopen.pin(reopen.journal().live_cursor()).unwrap();
        let updated = PinnedValidation::validate(updated_pin, &source, &shapes).unwrap();
        assert_eq!(updated.kept(), &replacement);
        assert!(updated.report().conforms);
        require_current_revision(updated.revision(), &reopen).unwrap();
        assert!(matches!(
            require_current_revision(displayed.revision(), &reopen),
            Err(PinnedValidationError::Stale { displayed: old, current })
                if old == *displayed.revision() && current == *updated.revision()
        ));

        let historical = PinnedValidation::validate(historic, &source, &shapes).unwrap();
        assert_eq!(historical.revision(), displayed.revision());
        let pinned_evidence = displayed.pin().kept_page_claims(&source).unwrap().unwrap();
        assert_eq!(pinned_evidence, stored);
        let evidence = historical.kept();
        let report = historical.report();
        assert_eq!(evidence, &stored);
        assert_eq!(evidence.claims.blocks[0].order, 5);
        assert_eq!(evidence.claims.diagnostics[0].order, 6);
        assert!(!report.conforms);
        let [finding] = report.findings.as_slice() else {
            panic!("Expected one finding");
        };
        assert_eq!(
            finding.path.as_ref().and_then(|path| path.predicate()),
            Some(&NamedNode::new_unchecked("https://example.test/required"))
        );
    });
}

#[test]
fn a_clock_value_is_not_inferred_evidence() {
    pollster::block_on(async {
        let sessions = MereSessions::new(MemoryBackend::new());
        let author = Author::user();
        let manifest = sessions.mint(author.clone(), None).await.unwrap();
        let mut session = sessions.open(manifest.session_id).await.unwrap();
        let source = NamedNode::new_unchecked("urn:fixture:clock");
        let claims = interpret(
            &ContextCache::new(),
            "https://example.test/",
            [(1, r#"{"@id":"urn:river","urn:seen":"yes"}"#)],
        );
        session
            .admit_page_claims(author, &source, &claims, SystemTime::now())
            .await
            .unwrap();
        let pin = session.pin(session.journal().live_cursor()).unwrap();
        let shapes: Graph = mere::parse_turtle(
            r#"
                @prefix sh: <http://www.w3.org/ns/shacl#> .
                <urn:shape> a sh:NodeShape ;
                    sh:targetNode <urn:river> ;
                    sh:sparql [ sh:select "SELECT $this ?value WHERE { BIND(NOW() AS ?value) }" ] .
            "#,
            None,
        )
        .unwrap()
        .quads(View::Live)
        .map(|q| Triple::new(q.subject, q.predicate, q.object))
        .collect();
        let rules = mere::rules::admit(
            "RULE { ?s <urn:known> ?v } WHERE { ?s <urn:seen> ?v }",
            None,
        )
        .unwrap();
        let cancelled = ValidationOptions {
            cancellation: Some(mere::query::CancellationToken::with_check(|| true)),
            ..Default::default()
        };
        let baseline = PinnedValidation::validate_with_rules_options(
            session.pin(session.journal().live_cursor()).unwrap(),
            &source,
            &shapes,
            &rules,
            &[],
            &EvalOptions::default(),
            &cancelled,
        );
        assert!(matches!(
            baseline,
            Err(PinnedValidationError::IncompleteBaseline(Ended::Cancelled))
        ));
        let check = PinnedValidation::validate_with_rules(
            pin,
            &source,
            &shapes,
            &rules,
            &[],
            &EvalOptions::default(),
        )
        .unwrap();
        let [finding] = check.report().findings.as_slice() else {
            panic!("Expected one finding");
        };
        assert!(
            matches!(&finding.value, Some(Term::Literal(value)) if value.datatype() == &oxrdf::vocab::xsd::DATE_TIME)
        );
        assert!(!check.finding_depends_on_inference(finding));
    });
}

fn required_property_shapes() -> Graph {
    mere::parse_turtle(
        r#"
@prefix sh: <http://www.w3.org/ns/shacl#> .
@prefix ex: <https://example.test/> .
ex:shape a sh:NodeShape ;
    sh:targetNode <https://example.test/field-notes#river> ;
    sh:property [ sh:path ex:required ; sh:minCount 1 ] .
"#,
        None,
    )
    .unwrap()
    .quads(View::Live)
    .map(|quad| Triple::new(quad.subject, quad.predicate, quad.object))
    .collect()
}

#[test]
fn another_predicate_does_not_turn_a_recursive_detail_into_inferred_evidence() {
    pollster::block_on(async {
        let sessions = MereSessions::new(MemoryBackend::new());
        let author = Author::user();
        let manifest = sessions.mint(author.clone(), None).await.unwrap();
        let mut session = sessions.open(manifest.session_id).await.unwrap();
        let source = NamedNode::new_unchecked("urn:fixture:circles");
        let json = r#"[
            {"@id":"urn:n6","urn:next":[{"@id":"urn:n4"}]},
            {"@id":"urn:n3","urn:next":[{"@id":"urn:n1"},{"@id":"urn:n6"},{"@id":"urn:n2"},{"@id":"urn:n5"}],"urn:up":[{"@id":"urn:n1"}]},
            {"@id":"urn:n5","urn:next":[{"@id":"urn:n5"},{"@id":"urn:n2"},{"@id":"urn:n6"}],"urn:up":[{"@id":"urn:n3"}]},
            {"@id":"urn:n1","urn:next":[{"@id":"urn:n2"}]},
            {"@id":"urn:n2","urn:next":[{"@id":"urn:n6"},{"@id":"urn:n3"}]},
            {"@id":"urn:n0","urn:next":[{"@id":"urn:n4"}]},
            {"@id":"urn:n4","urn:up":[{"@id":"urn:n5"}]}
        ]"#;
        let claims = interpret(&ContextCache::new(), "https://example.test/", [(1, json)]);
        session
            .admit_page_claims(author, &source, &claims, SystemTime::now())
            .await
            .unwrap();
        let shapes:Graph=mere::parse_turtle(r#"@prefix sh: <http://www.w3.org/ns/shacl#> .
            @prefix : <urn:> .
            :S sh:targetSubjectsOf :next ; sh:property [ sh:path :next ; sh:node :T ] .
            :T sh:targetObjectsOf :next ; sh:and ( [ sh:path :next ; sh:node :S ] :S ) ; sh:node :R .
            :P sh:path :next ; sh:or ( [ sh:path :next ; sh:minCount 1 ; sh:node :S ] [ sh:path :end ; sh:minCount 1 ] ) ; sh:minCount 1 ; sh:severity sh:Debug .
            :R sh:or ( [ sh:path :up ; sh:someValue :R ] [ sh:path :end ; sh:minCount 1 ] ) ."#,None).unwrap().quads(View::Live)
            .map(|q|Triple::new(q.subject,q.predicate,q.object)).collect();
        let rules = mere::rules::admit(
            "RULE { ?s <urn:known> ?v } WHERE { ?s <urn:next> ?v }",
            None,
        )
        .unwrap();
        for recursion in [
            mere_shacl::Recursion::Least,
            mere_shacl::Recursion::Greatest,
        ] {
            let check = PinnedValidation::validate_with_rules_options(
                session.pin(session.journal().live_cursor()).unwrap(),
                &source,
                &shapes,
                &rules,
                &[],
                &EvalOptions::default(),
                &ValidationOptions {
                    recursion,
                    ..Default::default()
                },
            )
            .unwrap();
            assert_eq!(check.report().ended, Ended::Complete);
            assert!(
                check
                    .report()
                    .findings
                    .iter()
                    .any(|f| !f.details().is_empty())
            );
            assert_eq!(check.report().findings, check.asserted_findings);
            assert!(
                check
                    .report()
                    .findings
                    .iter()
                    .all(|f| !check.finding_depends_on_inference(f))
            );
        }
    });
}
