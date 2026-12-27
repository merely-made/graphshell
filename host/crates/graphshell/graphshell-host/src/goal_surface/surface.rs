#[cfg(feature = "goal-surface-model")]
use super::model_path;
use super::{Budgets, GoalRunView, RetainedPages, RetainedTraversalReceipt};
use cambium::TextInput;
use eidetic_search::goal::GoalSettings;
use gather::retained_traversal::{RetainedLimits, RetainedSeed, run_retained_traversal};
use gather::traversal::TraversalPolicy;
use std::rc::Rc;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Start {
    All,
    Source(usize),
}

pub struct GoalSurface {
    pub(super) pages: Rc<RetainedPages>,
    pub goal: TextInput,
    pub max_visits: TextInput,
    pub max_depth: TextInput,
    pub start: Start,
    pub run: Option<GoalRunView>,
    pub receipt: Option<RetainedTraversalReceipt>,
    pub notice: Option<String>,
    pub intro: Option<String>,
    pub heading: bool,
    #[cfg(feature = "goal-surface-model")]
    pub model: model_path::ModelPanel,
}

impl GoalSurface {
    pub fn new(pages: Rc<RetainedPages>) -> Self {
        let defaults = TraversalPolicy::default();
        Self {
            pages,
            goal: TextInput::new(""),
            max_visits: TextInput::new(defaults.max_nodes.to_string()),
            max_depth: TextInput::new(defaults.max_depth.to_string()),
            start: Start::All,
            run: None,
            receipt: None,
            notice: None,
            intro: None,
            heading: true,
            #[cfg(feature = "goal-surface-model")]
            model: model_path::ModelPanel::default(),
        }
    }

    pub fn replace_pages(&mut self, pages: Rc<RetainedPages>) {
        if let Start::Source(i) = self.start {
            if i >= pages.sources().len() {
                self.start = Start::All;
            }
        }
        self.pages = pages;
        self.notice = None;
    }

    pub fn pages(&self) -> &RetainedPages {
        &self.pages
    }

    fn number<T: std::str::FromStr>(input: &TextInput, what: &str) -> Result<T, String> {
        input
            .text()
            .trim()
            .parse()
            .map_err(|_| format!("{what} must be a whole number."))
    }

    pub fn limits(&self) -> Result<(TraversalPolicy, RetainedLimits, Budgets), String> {
        let max_nodes: usize = Self::number(&self.max_visits, "Visits")?;
        let max_depth: u32 = Self::number(&self.max_depth, "Depth")?;
        if max_nodes == 0 {
            return Err("Visits must be at least 1.".into());
        }
        let policy = TraversalPolicy {
            max_nodes,
            max_depth,
            ..TraversalPolicy::default()
        };
        let limits = RetainedLimits::default();
        let budgets = Budgets {
            max_nodes,
            max_depth,
            max_requests: limits.max_requests,
            max_bytes: limits.max_bytes,
        };
        Ok((policy, limits, budgets))
    }

    pub fn run(&mut self) {
        self.notice = None;
        let (policy, limits, budgets) = match self.limits() {
            Ok(all) => all,
            Err(refusal) => return self.notice = Some(refusal),
        };
        let sources = self.pages.sources();
        let chosen: Vec<_> = match self.start {
            Start::All => sources.iter().map(|(s, _)| s.clone()).collect(),
            Start::Source(i) => sources.get(i).map(|(s, _)| s.clone()).into_iter().collect(),
        };
        let seeds: Vec<RetainedSeed> = chosen
            .into_iter()
            .map(|source| RetainedSeed {
                source,
                version: None,
            })
            .collect();
        if seeds.is_empty() {
            return self.notice = Some("Nothing is retained to start from.".into());
        }
        let goal = self.goal.text().to_owned();
        #[cfg(feature = "goal-surface-model")]
        if self.model.enabled {
            if let Err(refusal) =
                eidetic_search::goal::GoalAssessor::new(&goal, GoalSettings::default())
            {
                return self.notice = Some(format!("The goal cannot be searched: {refusal}"));
            }
            if self.model.running {
                return self.notice = Some("A model run is still going; wait for it.".into());
            }
            return self.run_with_model(model_path::Request {
                seeds,
                goal,
                policy,
                limits,
                budgets,
            });
        }
        self.run_lexical(seeds, &goal, policy, limits, budgets);
    }

    pub(super) fn run_lexical(
        &mut self,
        seeds: Vec<RetainedSeed>,
        goal: &str,
        policy: TraversalPolicy,
        limits: RetainedLimits,
        budgets: Budgets,
    ) {
        let mut provider = self.pages.provider();
        match run_retained_traversal(
            &mut provider,
            seeds,
            goal,
            GoalSettings::default(),
            policy,
            limits,
            || false,
        ) {
            Ok(report) => {
                self.run = Some(GoalRunView::build(&report, &self.pages, budgets));
                self.receipt = Some(report.receipt());
            },
            Err(refusal) => self.notice = Some(format!("The goal cannot be searched: {refusal}")),
        }
    }
}
