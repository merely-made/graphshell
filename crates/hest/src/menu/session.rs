use super::{Command, CommandChoices, CommandSet};

#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct MenuSession {
    pub query: String,
    pub context: Option<String>,
    pub selected: Option<usize>,
    pub focus_search: bool,
    pub all: bool,
}

impl MenuSession {
    pub fn open(context: Option<&str>) -> Self {
        Self {
            context: context.map(str::to_string),
            focus_search: true,
            ..Self::default()
        }
    }

    pub fn set_query(&mut self, query: &str) {
        if self.query != query {
            self.query = query.to_string();
            self.selected = None;
        }
    }

    pub fn expand_all(&mut self) {
        self.all = true;
        self.selected = None;
    }

    pub fn step(&mut self, delta: isize, count: usize) {
        if count == 0 {
            self.selected = None;
            return;
        }
        let count = count as isize;
        self.selected = Some(match self.selected {
            Some(current) => (current as isize + delta).rem_euclid(count) as usize,
            None if delta >= 0 => 0,
            None => (count - 1) as usize,
        });
    }

    pub fn rows<'a>(&self, set: &'a CommandSet, choices: &CommandChoices) -> Vec<&'a Command> {
        if self.all && self.query.trim().is_empty() {
            return set.commands().iter().collect();
        }
        set.menu(choices, self.context.as_deref(), &self.query)
    }

    pub fn chosen<'a>(&self, rows: &[&'a Command]) -> Option<&'a Command> {
        match self.selected {
            Some(index) => rows.get(index).copied(),
            None => rows
                .iter()
                .copied()
                .find(|command| command.disabled_reason.is_none()),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn set() -> CommandSet {
        let mut set = CommandSet::new().with_defaults(["zoom-in"]);
        for (id, category) in [("open", "node"), ("zoom-in", "canvas"), ("add", "canvas")] {
            set.register(Command::new(id, id, category, crate::EffectClass::Curation));
        }
        set
    }

    fn ids<'a>(rows: &[&'a Command]) -> Vec<&'a str> {
        rows.iter().map(|command| command.id.as_str()).collect()
    }

    #[test]
    fn a_fresh_session_asks_for_focus_and_shows_its_context_first() {
        let session = MenuSession::open(Some("node"));
        assert!(session.focus_search);
        assert_eq!(session.selected, None);
        assert_eq!(
            ids(&session.rows(&set(), &CommandChoices::default())),
            ["open", "zoom-in"]
        );
    }

    #[test]
    fn the_highlight_wraps_and_starts_over_when_the_rows_change() {
        let mut session = MenuSession::open(None);
        session.step(-1, 3);
        assert_eq!(
            session.selected,
            Some(2),
            "first move up lands on the last row"
        );
        session.step(1, 3);
        assert_eq!(session.selected, Some(0), "wraps");
        session.step(1, 3);
        session.set_query("add");
        assert_eq!(session.selected, None);
        session.step(1, 0);
        assert_eq!(session.selected, None, "no rows, no highlight");
    }

    #[test]
    fn expanded_shows_every_command_until_a_query_searches() {
        let set = set();
        let choices = CommandChoices::default();
        let mut session = MenuSession::open(None);
        assert_eq!(ids(&session.rows(&set, &choices)), ["zoom-in"]);
        session.expand_all();
        assert_eq!(
            ids(&session.rows(&set, &choices)),
            ["open", "zoom-in", "add"]
        );
        session.set_query("ad");
        assert_eq!(ids(&session.rows(&set, &choices)), ["add"]);
    }

    #[test]
    fn enter_runs_the_highlight_else_the_first_available() {
        let mut set = set();
        set.set_disabled("open", Some("nothing selected".into()));
        let mut session = MenuSession::open(Some("node"));
        let rows = session.rows(&set, &CommandChoices::default());
        assert_eq!(
            session.chosen(&rows).map(|c| c.id.as_str()),
            Some("zoom-in")
        );
        session.step(1, rows.len());
        assert_eq!(session.chosen(&rows).map(|c| c.id.as_str()), Some("open"));
    }
}
