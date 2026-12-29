mod basic;
mod columns_border_image;
mod error_cases;
mod grid;
mod mask;
mod transition_animation;
mod var_pending;

fn assert_animation_reset_declarations(result: &[super::MatchingDecl]) {
    assert_eq!(result.len(), 11);
    let resets: Vec<_> = result[8..]
        .iter()
        .map(|(property, value, _, _)| (property.as_str(), value.as_str()))
        .collect();
    assert_eq!(
        resets,
        [
            ("animation-timeline", "auto"),
            ("animation-range-start", "normal"),
            ("animation-range-end", "normal"),
        ]
    );
}
