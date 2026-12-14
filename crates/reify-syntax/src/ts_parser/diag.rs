#[cfg(test)]
mod tests {
    use reify_core::SourceSpan;
    use tree_sitter::Node;

    use super::super::fault_diagnosis::with_root;
    use super::DiagSink;

    fn first_child_of_kind<'t>(root: Node<'t>, kind: &str) -> Node<'t> {
        let mut cursor = root.walk();
        root.children(&mut cursor)
            .find(|child| child.kind() == kind)
            .unwrap_or_else(|| panic!("fixture must contain a top-level {kind}"))
    }

    #[test]
    fn a_mark_tells_whether_anything_was_emitted_after_it() {
        let sink = DiagSink::new("structure S {}\n");
        assert!(sink.is_empty());
        let mark = sink.mark();
        assert!(!sink.emitted_since(&mark));
        sink.push_error("first".to_string(), SourceSpan::new(0, 1));
        assert!(sink.emitted_since(&mark));
        assert!(!sink.is_empty());
        let later = sink.mark();
        assert!(!sink.emitted_since(&later));
    }

    #[test]
    fn a_fault_error_quotes_the_construct_and_points_at_its_first_fault() {
        let source = "@foo(1 +)\nstructure S { param x: Real }";
        let missing_operand = source.find("+)").expect("fixture holds `+)`") + 1;
        with_root(source, |root| {
            let annotation = first_child_of_kind(root, "annotation");
            assert!(
                annotation.has_error(),
                "the fixture must carry a fault inside the annotation"
            );
            assert_ne!(annotation.start_byte(), missing_operand);

            let sink = DiagSink::new(source);
            sink.push_fault_error_with_excerpt(annotation, "invalid annotation");
            let errors = sink.into_inner();

            assert_eq!(errors.len(), 1, "{errors:?}");
            assert_eq!(errors[0].message, "invalid annotation: @foo(1 +)");
            assert_eq!(errors[0].span.start as usize, missing_operand, "{errors:?}");
        });
    }

    #[test]
    fn a_snippet_of_a_multi_line_node_is_its_first_line_marked_as_cut() {
        let source = "structure S {\n  let a = 1\n}\n";
        with_root(source, |root| {
            let structure = first_child_of_kind(root, "structure_definition");
            assert_eq!(DiagSink::new(source).snippet(structure), "structure S {…");
        });
    }

    #[test]
    fn into_inner_returns_the_errors_in_push_order() {
        let sink = DiagSink::new("structure S {}\n");
        for message in ["first", "second", "third"] {
            sink.push_error(message.to_string(), SourceSpan::new(0, 1));
        }
        let messages: Vec<String> = sink.into_inner().into_iter().map(|e| e.message).collect();
        assert_eq!(messages, ["first", "second", "third"]);
    }
}
