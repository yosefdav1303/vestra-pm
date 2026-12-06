//! What the task pages share.

use rune_kit::SelectOption;

use crate::App;

pub fn project_options(s: &App, none: &'static str) -> Vec<SelectOption> {
    let mut options = vec![SelectOption::new("", none)];
    options.extend(
        s.store
            .projects
            .iter()
            .filter(|project| project.status != "archived")
            .map(|project| SelectOption::new(project.id.to_string(), project.name.clone())),
    );
    options
}
