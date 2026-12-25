use serde::{Deserialize, Serialize};

pub const VERSION: u16 = 1;

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Verdict {
    Joined,
    Left,
    Expired,
    Revoked,
    NotJoined,
    NotAdmitted,
}

impl Verdict {
    pub fn name(self) -> &'static str {
        match self {
            Self::Joined => "joined",
            Self::Left => "left",
            Self::Expired => "expired",
            Self::Revoked => "revoked",
            Self::NotJoined => "not_joined",
            Self::NotAdmitted => "not_admitted",
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Access {
    Manage,
    Write,
    Read,
    Pull,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct Membership {
    pub members: u32,
    pub access: Access,
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct Grant {
    pub expires_at_ms: Option<u64>,
    pub expired_at_ms: Option<u64>,
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct Revocation {
    pub by: Option<[u8; 32]>,
    pub at_ms: Option<u64>,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Reading {
    Continues,
    Cut,
    Unknown,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct LifecycleReport {
    pub version: u16,
    pub verdict: Verdict,
    pub reason: Option<String>,
    pub membership: Option<Membership>,
    pub grant: Option<Grant>,
    pub revocation: Option<Revocation>,
    pub reading: Reading,
    pub now_ms: u64,
}

impl LifecycleReport {
    pub fn new(verdict: Verdict, reason: Option<String>, now_ms: u64) -> Self {
        Self {
            version: VERSION,
            verdict,
            reason,
            membership: None,
            grant: None,
            revocation: None,
            reading: Reading::Unknown,
            now_ms,
        }
    }

    pub fn check_invariants(&self) -> Result<(), String> {
        match (self.verdict, self.reason.as_deref()) {
            (Verdict::Joined, None) => Ok(()),
            (Verdict::Joined, Some(_)) => Err("joined carries a refusal reason".into()),
            (verdict, None) => Err(format!("{} carries no reason", verdict.name())),
            (_, Some(reason)) if reason.trim().is_empty() => Err("reason is empty".into()),
            _ => Ok(()),
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Clock {
    Fixed,
    System,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct Capabilities {
    pub grant_is_all_authority: bool,
    pub cuts_reading_on_revoke: bool,
    pub receipts_duplicate_replay: bool,
    pub clock: Clock,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Step {
    Fresh,
    InviteWrongTarget,
    Join,
    Leave,
    Rejoin,
    Reconnect,
    Expire,
    ReconnectAfterExpiry,
    Revoke,
    ReplayDuplicate,
}

impl Step {
    pub fn name(self) -> &'static str {
        match self {
            Self::Fresh => "fresh",
            Self::InviteWrongTarget => "invite_wrong_target",
            Self::Join => "join",
            Self::Leave => "leave",
            Self::Rejoin => "rejoin",
            Self::Reconnect => "reconnect",
            Self::Expire => "expire",
            Self::ReconnectAfterExpiry => "reconnect_after_expiry",
            Self::Revoke => "revoke",
            Self::ReplayDuplicate => "replay_duplicate",
        }
    }
}

pub trait LifecycleDriver {
    fn invite_wrong_target(&mut self) -> Result<(), String>;
    fn invite(&mut self) -> Result<(), String>;
    fn join(&mut self) -> Result<(), String>;
    fn report(&mut self) -> LifecycleReport;
    fn leave(&mut self) -> Result<(), String>;
    fn rejoin(&mut self) -> Result<(), String>;
    fn restart(&mut self) -> Result<(), String> {
        Ok(())
    }
    fn reconnect(&mut self) -> Result<(), String>;
    fn expire(&mut self) -> Result<(), String>;
    fn revoke(&mut self) -> Result<(), String>;
    fn replay_duplicate(&mut self) -> Result<(), String>;
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct Conformance {
    pub capabilities: Capabilities,
    pub steps: Vec<(Step, LifecycleReport)>,
}

impl Conformance {
    pub fn at(&self, step: Step) -> Option<&LifecycleReport> {
        self.steps
            .iter()
            .find(|(recorded, _)| *recorded == step)
            .map(|(_, report)| report)
    }
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct Failure {
    pub step: Step,
    pub mismatch: String,
}

impl core::fmt::Display for Failure {
    fn fmt(&self, formatter: &mut core::fmt::Formatter<'_>) -> core::fmt::Result {
        write!(formatter, "{}: {}", self.step.name(), self.mismatch)
    }
}

impl std::error::Error for Failure {}

fn fail(step: Step, mismatch: impl Into<String>) -> Failure {
    Failure {
        step,
        mismatch: mismatch.into(),
    }
}

fn record(
    driver: &mut impl LifecycleDriver,
    steps: &mut Vec<(Step, LifecycleReport)>,
    step: Step,
) -> Result<LifecycleReport, Failure> {
    let report = driver.report();
    report
        .check_invariants()
        .map_err(|mismatch| fail(step, mismatch))?;
    if report.version != VERSION {
        return Err(fail(
            step,
            format!("report version {} is not {VERSION}", report.version),
        ));
    }
    if let Some((_, previous)) = steps.last()
        && report.now_ms < previous.now_ms
    {
        return Err(fail(step, "the clock went backwards"));
    }
    steps.push((step, report.clone()));
    Ok(report)
}

fn expect_verdict(step: Step, report: &LifecycleReport, want: Verdict) -> Result<(), Failure> {
    if report.verdict == want {
        return Ok(());
    }
    Err(fail(
        step,
        format!(
            "verdict {} where {} was due",
            report.verdict.name(),
            want.name()
        ),
    ))
}

fn expect_refused(step: Step, outcome: Result<(), String>) -> Result<(), Failure> {
    match outcome {
        Ok(()) => Err(fail(step, "admitted where a refusal was due")),
        Err(reason) if reason.trim().is_empty() => Err(fail(step, "refused without a reason")),
        Err(_) => Ok(()),
    }
}

fn expect_admitted(step: Step, outcome: Result<(), String>) -> Result<(), Failure> {
    outcome.map_err(|reason| fail(step, format!("refused: {reason}")))
}

pub fn conform(
    driver: &mut impl LifecycleDriver,
    caps: &Capabilities,
) -> Result<Conformance, Failure> {
    let mut steps = Vec::new();

    let report = record(driver, &mut steps, Step::Fresh)?;
    expect_verdict(Step::Fresh, &report, Verdict::NotJoined)?;

    expect_refused(Step::InviteWrongTarget, driver.invite_wrong_target())?;
    let report = record(driver, &mut steps, Step::InviteWrongTarget)?;
    expect_verdict(Step::InviteWrongTarget, &report, Verdict::NotJoined)?;

    expect_admitted(Step::Join, driver.invite())?;
    expect_admitted(Step::Join, driver.join())?;
    let report = record(driver, &mut steps, Step::Join)?;
    expect_verdict(Step::Join, &report, Verdict::Joined)?;
    if report.membership.is_none() {
        return Err(fail(Step::Join, "joined without membership"));
    }
    if report.grant.is_none() {
        return Err(fail(Step::Join, "joined without grant facts"));
    }

    expect_admitted(Step::Leave, driver.leave())?;
    let report = record(driver, &mut steps, Step::Leave)?;
    expect_verdict(Step::Leave, &report, Verdict::Left)?;

    expect_admitted(Step::Rejoin, driver.rejoin())?;
    let report = record(driver, &mut steps, Step::Rejoin)?;
    expect_verdict(Step::Rejoin, &report, Verdict::Joined)?;

    expect_admitted(Step::Reconnect, driver.restart())?;
    expect_admitted(Step::Reconnect, driver.reconnect())?;
    let report = record(driver, &mut steps, Step::Reconnect)?;
    expect_verdict(Step::Reconnect, &report, Verdict::Joined)?;
    let before_expiry = report.now_ms;

    expect_admitted(Step::Expire, driver.expire())?;
    let report = record(driver, &mut steps, Step::Expire)?;
    expect_verdict(Step::Expire, &report, Verdict::Expired)?;
    match report.grant {
        Some(Grant {
            expired_at_ms: Some(_),
            ..
        }) => {},
        _ => return Err(fail(Step::Expire, "expired without an expired_at_ms")),
    }
    if caps.clock == Clock::Fixed && report.now_ms == before_expiry {
        return Err(fail(Step::Expire, "a fixed clock did not advance"));
    }

    let step = Step::ReconnectAfterExpiry;
    let outcome = driver.reconnect();
    if caps.grant_is_all_authority {
        expect_refused(step, outcome)?;
    } else {
        expect_admitted(step, outcome)?;
    }
    let report = record(driver, &mut steps, step)?;
    expect_verdict(step, &report, Verdict::Expired)?;

    expect_admitted(Step::Revoke, driver.revoke())?;
    let report = record(driver, &mut steps, Step::Revoke)?;
    expect_verdict(Step::Revoke, &report, Verdict::Revoked)?;
    if report.revocation.is_none() {
        return Err(fail(Step::Revoke, "revoked without revocation facts"));
    }
    let due = if caps.cuts_reading_on_revoke {
        Reading::Cut
    } else {
        Reading::Continues
    };
    if report.reading != due {
        return Err(fail(
            Step::Revoke,
            format!("reading {:?} where {due:?} was declared", report.reading),
        ));
    }

    if caps.receipts_duplicate_replay {
        let before = report;
        expect_admitted(Step::ReplayDuplicate, driver.replay_duplicate())?;
        let after = record(driver, &mut steps, Step::ReplayDuplicate)?;
        if after != before {
            return Err(fail(
                Step::ReplayDuplicate,
                "a duplicate changed the report",
            ));
        }
    }

    Ok(Conformance {
        capabilities: *caps,
        steps,
    })
}

#[cfg(test)]
mod tests;
