use crate::cli::commands::stage::{queue_has_ended, ProjectStatusRow};

// One project state has one recommended step. This reads the same rows `status`
// prints, so the menu and the status table cannot disagree about a stage. It only
// decides; running the step stays with the production commands.
#[derive(Clone, Debug, Eq, PartialEq)]
pub(super) enum NextStep {
    RunHere {
        stage: String,
    },
    Submit {
        stage: String,
    },
    Wait {
        stage: String,
        done: usize,
        total: usize,
        failed: usize,
    },
    Collect {
        stage: String,
    },
    Retry {
        stage: String,
        failed: usize,
    },
    Inspect {
        stage: String,
        has_frames: bool,
    },
    Finished,
}

#[derive(Clone, Debug, Eq, PartialEq)]
pub(super) struct ProjectPlan {
    pub(super) step: NextStep,
    // A stage whose collected output is usable but which has failed frames. One
    // conformer that never converges must not hold up the rest of the project, so
    // this is an offer beside the next step, not a step of its own.
    pub(super) retryable: Option<(String, usize)>,
}

impl ProjectPlan {
    // The stage whose failed frames decide what the user does next.
    pub(super) fn failed_stage(&self) -> Option<&str> {
        match &self.step {
            NextStep::Retry { stage, .. } => Some(stage),
            _ => self.retryable.as_ref().map(|(stage, _)| stage.as_str()),
        }
    }
}

pub(super) fn plan_project(rows: &[ProjectStatusRow]) -> ProjectPlan {
    let mut retryable = None;
    for row in rows {
        let counts = row.counts.unwrap_or_default();
        let stage = row.stage.clone();
        let step = match row.next.as_str() {
            "done" => continue,
            "plan" => NextStep::RunHere { stage },
            "submit" => NextStep::Submit { stage },
            "wait" => NextStep::Wait {
                stage,
                done: 0,
                total: 0,
                failed: 0,
            },
            // Frames left pending with no job id mean `sbatch` never accepted the
            // script, so waiting would wait forever.
            "collect" | "retry" if counts.active > 0 && row.job == "-" => {
                NextStep::Submit { stage }
            }
            "collect" | "retry" if counts.active > 0 && !queue_has_ended(&row.queue) => {
                NextStep::Wait {
                    stage,
                    done: counts.ok,
                    total: counts.total,
                    failed: counts.failed,
                }
            }
            // Local stages collect as they finish, so this one was interrupted, and
            // its stage files resume completed frames when it runs again.
            "collect" if row.scheduler == "local" => NextStep::RunHere { stage },
            "collect" => NextStep::Collect { stage },
            "retry" if counts.active > 0 => NextStep::Collect { stage },
            "retry" if row.output == "ok" => {
                retryable = Some((stage, counts.failed));
                continue;
            }
            "retry" => NextStep::Retry {
                stage,
                failed: counts.failed,
            },
            _ => NextStep::Inspect {
                stage,
                has_frames: row.counts.is_some(),
            },
        };
        return ProjectPlan { step, retryable };
    }
    ProjectPlan {
        step: NextStep::Finished,
        retryable,
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::cli::commands::stage::StageFrameCounts;

    fn row(stage: &str, next: &str) -> ProjectStatusRow {
        ProjectStatusRow {
            stage: stage.to_string(),
            command: "workflow".to_string(),
            scheduler: "slurm".to_string(),
            job: "42".to_string(),
            queue: "running".to_string(),
            frames: "-".to_string(),
            output: "missing".to_string(),
            next: next.to_string(),
            counts: None,
            computes: true,
            notice: None,
        }
    }

    fn counts(ok: usize, failed: usize, active: usize) -> Option<StageFrameCounts> {
        Some(StageFrameCounts {
            total: ok + failed + active,
            ok,
            failed,
            active,
        })
    }

    #[test]
    fn finished_stages_are_skipped_in_order() {
        let plan = plan_project(&[row("a", "done"), row("b", "submit"), row("c", "plan")]);
        assert_eq!(
            plan.step,
            NextStep::Submit {
                stage: "b".to_string()
            }
        );
        assert_eq!(plan_project(&[row("a", "done")]).step, NextStep::Finished);
    }

    #[test]
    fn running_frames_wait_while_the_queue_still_has_the_job() {
        let mut running = row("a", "collect");
        running.counts = counts(3, 0, 2);
        assert_eq!(
            plan_project(&[running]).step,
            NextStep::Wait {
                stage: "a".to_string(),
                done: 3,
                total: 5,
                failed: 0
            }
        );
    }

    #[test]
    fn running_frames_are_collected_once_the_job_has_left_the_queue() {
        let mut stale = row("a", "collect");
        stale.counts = counts(3, 0, 2);
        stale.queue = "not-in-queue".to_string();
        assert_eq!(
            plan_project(&[stale]).step,
            NextStep::Collect {
                stage: "a".to_string()
            }
        );
    }

    #[test]
    fn failed_frames_do_not_interrupt_frames_still_running() {
        let mut mixed = row("a", "retry");
        mixed.counts = counts(3, 1, 1);
        assert!(matches!(
            plan_project(&[mixed]).step,
            NextStep::Wait { failed: 1, .. }
        ));
    }

    #[test]
    fn retry_is_the_next_step_until_there_is_something_to_continue_from() {
        let mut failed = row("a", "retry");
        failed.counts = counts(3, 1, 0);
        failed.queue = "completed".to_string();
        assert_eq!(
            plan_project(std::slice::from_ref(&failed)).step,
            NextStep::Retry {
                stage: "a".to_string(),
                failed: 1
            }
        );

        failed.output = "ok".to_string();
        let plan = plan_project(&[failed, row("b", "submit")]);
        assert_eq!(
            plan.step,
            NextStep::Submit {
                stage: "b".to_string()
            }
        );
        assert_eq!(plan.retryable, Some(("a".to_string(), 1)));
    }

    #[test]
    fn frames_with_no_job_mean_the_submission_never_happened() {
        let mut prepared = row("a", "collect");
        prepared.counts = counts(0, 0, 4);
        prepared.job = "-".to_string();
        prepared.queue = "-".to_string();
        assert_eq!(
            plan_project(&[prepared]).step,
            NextStep::Submit {
                stage: "a".to_string()
            }
        );
    }

    #[test]
    fn a_failed_stage_job_is_inspected() {
        let plan = plan_project(&[row("crest", "inspect")]);
        assert_eq!(
            plan.step,
            NextStep::Inspect {
                stage: "crest".to_string(),
                has_frames: false
            }
        );
    }
}
