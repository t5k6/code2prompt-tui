use super::state::DomainState;

/// Helper to get the list of selected extension names.
pub(super) fn get_selected_extensions(domain_state: &DomainState) -> Vec<String> {
    domain_state
        .extensions
        .items
        .iter()
        .zip(&domain_state.extensions.selected)
        .filter(|&((_e, _), sel)| *sel)
        .map(|((_e, _), _)| _e.clone())
        .collect()
}
