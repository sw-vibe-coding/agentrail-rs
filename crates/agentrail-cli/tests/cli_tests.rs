use agentrail_cli::commands::{
    abort, begin, complete, distill, history, init, insert, instructions, next, plan, rename,
    reopen, reorder, status,
};
use agentrail_core::{FailureMode, OutputContract, Procedure, SagaStatus, Skill, Trajectory};
use agentrail_store::{saga, skill, step, trajectory};
use tempfile::tempdir;

#[test]
fn init_creates_saga() {
    let tmp = tempdir().unwrap();
    init::run(tmp.path(), "my-feature", "Build a thing", false).unwrap();
    assert!(saga::saga_exists(tmp.path()));

    let config = saga::load_saga(tmp.path()).unwrap();
    assert_eq!(config.name, "my-feature");
}

#[test]
fn init_fails_when_saga_exists() {
    let tmp = tempdir().unwrap();
    init::run(tmp.path(), "s", "p", false).unwrap();
    assert!(init::run(tmp.path(), "s", "p", false).is_err());
}

#[test]
fn next_returns_2_when_no_saga() {
    let tmp = tempdir().unwrap();
    let code = next::run(tmp.path(), &next::NextArgs { strict: false }).unwrap();
    assert_eq!(code, 2);
}

#[test]
fn next_returns_0_after_init() {
    let tmp = tempdir().unwrap();
    init::run(tmp.path(), "s", "plan", false).unwrap();
    let code = next::run(tmp.path(), &next::NextArgs { strict: false }).unwrap();
    assert_eq!(code, 0);
}

#[test]
fn next_returns_1_when_complete() {
    let tmp = tempdir().unwrap();
    init::run(tmp.path(), "s", "plan", false).unwrap();

    let mut config = saga::load_saga(tmp.path()).unwrap();
    config.status = SagaStatus::Completed;
    saga::save_saga(tmp.path(), &config).unwrap();

    let code = next::run(tmp.path(), &next::NextArgs { strict: false }).unwrap();
    assert_eq!(code, 1);
}

#[test]
fn status_runs_after_init() {
    let tmp = tempdir().unwrap();
    init::run(tmp.path(), "my-saga", "plan", false).unwrap();
    status::run(tmp.path()).unwrap();
}

#[test]
fn full_workflow() {
    let tmp = tempdir().unwrap();

    // Init
    init::run(tmp.path(), "test-saga", "The master plan", false).unwrap();

    // Complete step 0, create step 1
    let args = complete::CompleteArgs {
        summary: Some("Initial setup done"),
        next_slug: Some("implement"),
        next_prompt: Some("Write the code"),
        next_context: vec![],
        next_role: "production",
        next_task_type: None,
        planned: vec![],
        done: false,
        reward: None,
        actions: None,
        failure_mode: None,
    };
    complete::run(tmp.path(), &args).unwrap();

    let config = saga::load_saga(tmp.path()).unwrap();
    assert_eq!(config.current_step, 1);

    // Next should show step 1
    let code = next::run(tmp.path(), &next::NextArgs { strict: false }).unwrap();
    assert_eq!(code, 0);

    // Begin step 1
    begin::run(tmp.path()).unwrap();
    let saga_dir = saga::saga_dir(tmp.path());
    let step_dir = step::find_step_dir(&saga_dir, 1).unwrap();
    let step_config = step::load_step(&step_dir).unwrap();
    assert_eq!(step_config.status, agentrail_core::StepStatus::InProgress);
    assert_eq!(step_config.role, agentrail_core::StepRole::Production);

    // Complete step 1, mark done
    let args2 = complete::CompleteArgs {
        summary: Some("Code written"),
        next_slug: None,
        next_prompt: None,
        next_context: vec![],
        next_role: "legacy",
        next_task_type: None,
        planned: vec![],
        done: true,
        reward: None,
        actions: None,
        failure_mode: None,
    };
    complete::run(tmp.path(), &args2).unwrap();

    let config = saga::load_saga(tmp.path()).unwrap();
    assert_eq!(config.status, SagaStatus::Completed);

    // Next should return 1 (complete)
    let code = next::run(tmp.path(), &next::NextArgs { strict: false }).unwrap();
    assert_eq!(code, 1);
}

#[test]
fn plan_view_and_update() {
    let tmp = tempdir().unwrap();
    init::run(tmp.path(), "s", "Original plan", false).unwrap();

    // View
    plan::run(tmp.path(), None).unwrap();

    // Update
    plan::run(tmp.path(), Some("New plan")).unwrap();

    let content = std::fs::read_to_string(tmp.path().join(".agentrail/plan.md")).unwrap();
    assert_eq!(content, "New plan");
}

#[test]
fn history_shows_steps() {
    let tmp = tempdir().unwrap();
    init::run(tmp.path(), "s", "p", false).unwrap();

    let args = complete::CompleteArgs {
        summary: Some("setup"),
        next_slug: Some("step1"),
        next_prompt: Some("do it"),
        next_context: vec![],
        next_role: "meta",
        next_task_type: None,
        planned: vec![],
        done: false,
        reward: None,
        actions: None,
        failure_mode: None,
    };
    complete::run(tmp.path(), &args).unwrap();

    history::run(tmp.path()).unwrap();
}

#[test]
fn abort_blocks_step() {
    let tmp = tempdir().unwrap();
    init::run(tmp.path(), "s", "p", false).unwrap();

    let args = complete::CompleteArgs {
        summary: Some("setup"),
        next_slug: Some("step1"),
        next_prompt: Some("do it"),
        next_context: vec![],
        next_role: "production",
        next_task_type: None,
        planned: vec![],
        done: false,
        reward: None,
        actions: None,
        failure_mode: None,
    };
    complete::run(tmp.path(), &args).unwrap();

    abort::run(tmp.path(), Some("stuck")).unwrap();

    let saga_dir = saga::saga_dir(tmp.path());
    let step_dir = step::find_step_dir(&saga_dir, 1).unwrap();
    let step_config = step::load_step(&step_dir).unwrap();
    assert_eq!(step_config.status, agentrail_core::StepStatus::Blocked);
}

#[test]
fn complete_with_planned_steps() {
    let tmp = tempdir().unwrap();
    init::run(tmp.path(), "s", "p", false).unwrap();

    let args = complete::CompleteArgs {
        summary: Some("setup"),
        next_slug: Some("step1"),
        next_prompt: Some("first"),
        next_context: vec![],
        next_role: "meta",
        next_task_type: None,
        planned: vec![
            "step2: do second thing".to_string(),
            "step3: do third thing".to_string(),
        ],
        done: false,
        reward: None,
        actions: None,
        failure_mode: None,
    };
    complete::run(tmp.path(), &args).unwrap();

    let saga_dir = saga::saga_dir(tmp.path());
    let steps = step::list_steps(&saga_dir).unwrap();
    assert_eq!(steps.len(), 3);
    assert_eq!(steps[0].1.slug, "step1");
    assert_eq!(steps[1].1.slug, "step2");
    assert_eq!(steps[2].1.slug, "step3");
}

#[test]
fn complete_with_task_type_and_next_shows_trajectories() {
    let tmp = tempdir().unwrap();
    init::run(tmp.path(), "s", "p", false).unwrap();
    let saga_dir = saga::saga_dir(tmp.path());

    // Pre-populate trajectories for the "tts" task type
    let t = Trajectory {
        task_type: "tts".to_string(),
        state: serde_json::json!({"script": "hello"}),
        action: "gradio_client".to_string(),
        result: "ok".to_string(),
        reward: 1,
        timestamp: "2026-03-20T10:00:00".to_string(),
    };
    trajectory::save_trajectory(&saga_dir, &t).unwrap();

    // Create step 1 with task_type "tts"
    let args = complete::CompleteArgs {
        summary: Some("setup"),
        next_slug: Some("gen-audio"),
        next_prompt: Some("Generate TTS audio"),
        next_context: vec![],
        next_role: "deterministic",
        next_task_type: Some("tts"),
        planned: vec![],
        done: false,
        reward: None,
        actions: None,
        failure_mode: None,
    };
    complete::run(tmp.path(), &args).unwrap();

    // Verify task_type was set
    let step_dir = step::find_step_dir(&saga_dir, 1).unwrap();
    let step_config = step::load_step(&step_dir).unwrap();
    assert_eq!(step_config.task_type, Some("tts".to_string()));

    // Next should succeed and include trajectory data (we just verify it runs)
    let code = next::run(tmp.path(), &next::NextArgs { strict: false }).unwrap();
    assert_eq!(code, 0);
}

#[test]
fn next_shows_skill_and_trajectories_together() {
    let tmp = tempdir().unwrap();
    init::run(tmp.path(), "s", "p", false).unwrap();
    let saga_dir = saga::saga_dir(tmp.path());

    // Save a skill doc for "tts"
    let s = Skill {
        task_type: "tts".to_string(),
        version: 2,
        updated_at: "2026-03-21T10:00:00".to_string(),
        distilled_from: 5,
        procedure: Procedure {
            summary: "Generate TTS audio".to_string(),
            steps: vec!["Read script".to_string(), "Call API".to_string()],
        },
        success_patterns: vec!["Use Gradio client".to_string()],
        common_failures: vec![FailureMode {
            mode: "wrong_api".to_string(),
            description: "Used HTTP instead of Gradio".to_string(),
            frequency: 3,
        }],
        output_contract: OutputContract {
            required_files: vec!["output.wav".to_string()],
            acceptance_checks: vec!["file-exists".to_string()],
        },
    };
    skill::save_skill(&saga_dir, &s).unwrap();

    // Save a trajectory
    let t = Trajectory {
        task_type: "tts".to_string(),
        state: serde_json::json!({}),
        action: "gradio_client".to_string(),
        result: "ok".to_string(),
        reward: 1,
        timestamp: "2026-03-21T09:00:00".to_string(),
    };
    trajectory::save_trajectory(&saga_dir, &t).unwrap();

    // Create step with task_type
    let args = complete::CompleteArgs {
        summary: Some("setup"),
        next_slug: Some("gen-audio"),
        next_prompt: Some("Generate TTS"),
        next_context: vec![],
        next_role: "deterministic",
        next_task_type: Some("tts"),
        planned: vec![],
        done: false,
        reward: None,
        actions: None,
        failure_mode: None,
    };
    complete::run(tmp.path(), &args).unwrap();

    // Next should show both skill and trajectory
    let code = next::run(tmp.path(), &next::NextArgs { strict: false }).unwrap();
    assert_eq!(code, 0);
}

#[test]
fn complete_records_trajectory_with_reward() {
    let tmp = tempdir().unwrap();
    init::run(tmp.path(), "s", "p", false).unwrap();
    let saga_dir = saga::saga_dir(tmp.path());

    // Create step 1 with task_type
    let args = complete::CompleteArgs {
        summary: Some("setup"),
        next_slug: Some("gen-audio"),
        next_prompt: Some("Generate TTS"),
        next_context: vec![],
        next_role: "deterministic",
        next_task_type: Some("tts"),
        planned: vec![],
        done: false,
        reward: None,
        actions: None,
        failure_mode: None,
    };
    complete::run(tmp.path(), &args).unwrap();

    // Begin and complete step 1 with reward
    begin::run(tmp.path()).unwrap();
    let args2 = complete::CompleteArgs {
        summary: Some("Generated TTS audio successfully"),
        next_slug: None,
        next_prompt: None,
        next_context: vec![],
        next_role: "legacy",
        next_task_type: None,
        planned: vec![],
        done: true,
        reward: Some(1),
        actions: Some("gradio_client /tts with reference voice"),
        failure_mode: None,
    };
    complete::run(tmp.path(), &args2).unwrap();

    // Verify trajectory was recorded
    let trajectories =
        trajectory::load_all_trajectories(&saga_dir.join("trajectories/tts")).unwrap();
    assert_eq!(trajectories.len(), 1);
    assert_eq!(trajectories[0].task_type, "tts");
    assert_eq!(trajectories[0].reward, 1);
    assert_eq!(
        trajectories[0].action,
        "gradio_client /tts with reference voice"
    );
    assert_eq!(trajectories[0].result, "success");
}

#[test]
fn complete_records_failure_trajectory() {
    let tmp = tempdir().unwrap();
    init::run(tmp.path(), "s", "p", false).unwrap();
    let saga_dir = saga::saga_dir(tmp.path());

    // Create step 1 with task_type
    let args = complete::CompleteArgs {
        summary: Some("setup"),
        next_slug: Some("gen-audio"),
        next_prompt: Some("Generate TTS"),
        next_context: vec![],
        next_role: "deterministic",
        next_task_type: Some("tts"),
        planned: vec![],
        done: false,
        reward: None,
        actions: None,
        failure_mode: None,
    };
    complete::run(tmp.path(), &args).unwrap();

    // Complete with failure
    let args2 = complete::CompleteArgs {
        summary: Some("TTS failed - used wrong API"),
        next_slug: None,
        next_prompt: None,
        next_context: vec![],
        next_role: "legacy",
        next_task_type: None,
        planned: vec![],
        done: true,
        reward: Some(-1),
        actions: Some("curl http://localhost:7860/tts"),
        failure_mode: Some("wrong_api"),
    };
    complete::run(tmp.path(), &args2).unwrap();

    let trajectories =
        trajectory::load_all_trajectories(&saga_dir.join("trajectories/tts")).unwrap();
    assert_eq!(trajectories.len(), 1);
    assert_eq!(trajectories[0].reward, -1);
    assert_eq!(trajectories[0].result, "failure: wrong_api");
}

#[test]
fn distill_generates_skill_from_trajectories() {
    let tmp = tempdir().unwrap();
    init::run(tmp.path(), "s", "p", false).unwrap();
    let saga_dir = saga::saga_dir(tmp.path());

    // Pre-populate trajectories
    for (action, reward, result) in [
        ("gradio_client /tts", 1i8, "success"),
        ("gradio_client /tts", 1, "success"),
        ("gradio_client /tts", 1, "success"),
        ("curl http://localhost/tts", -1, "failure: wrong_api"),
        ("curl http://localhost/tts", -1, "failure: wrong_api"),
    ] {
        let t = Trajectory {
            task_type: "tts".to_string(),
            state: serde_json::json!({}),
            action: action.to_string(),
            result: result.to_string(),
            reward,
            timestamp: "2026-03-22T10:00:00".to_string(),
        };
        trajectory::save_trajectory(&saga_dir, &t).unwrap();
    }

    // No skill exists yet
    assert!(skill::load_skill(&saga_dir, "tts").unwrap().is_none());

    // Distill
    distill::run(tmp.path(), "tts").unwrap();

    // Skill should now exist
    let s = skill::load_skill(&saga_dir, "tts").unwrap().unwrap();
    assert_eq!(s.task_type, "tts");
    assert_eq!(s.version, 1);
    assert_eq!(s.distilled_from, 5);
    assert!(!s.procedure.steps.is_empty());
    assert!(!s.common_failures.is_empty());
    assert_eq!(s.common_failures[0].mode, "wrong_api");
    assert_eq!(s.common_failures[0].frequency, 2);

    // Distill again increments version
    distill::run(tmp.path(), "tts").unwrap();
    let s2 = skill::load_skill(&saga_dir, "tts").unwrap().unwrap();
    assert_eq!(s2.version, 2);
}

#[test]
fn full_loop_complete_with_trajectory_then_distill_then_next() {
    let tmp = tempdir().unwrap();
    init::run(tmp.path(), "s", "p", false).unwrap();
    let saga_dir = saga::saga_dir(tmp.path());

    // Step 0 -> Step 1 (tts)
    let args = complete::CompleteArgs {
        summary: Some("setup"),
        next_slug: Some("gen-audio"),
        next_prompt: Some("Generate TTS"),
        next_context: vec![],
        next_role: "production",
        next_task_type: Some("tts"),
        planned: vec![],
        done: false,
        reward: None,
        actions: None,
        failure_mode: None,
    };
    complete::run(tmp.path(), &args).unwrap();

    // Complete step 1 with trajectory
    let args2 = complete::CompleteArgs {
        summary: Some("Generated audio"),
        next_slug: Some("gen-audio-2"),
        next_prompt: Some("Generate TTS for segment 2"),
        next_context: vec![],
        next_role: "production",
        next_task_type: Some("tts"),
        planned: vec![],
        done: false,
        reward: Some(1),
        actions: Some("gradio_client /tts"),
        failure_mode: None,
    };
    complete::run(tmp.path(), &args2).unwrap();

    // Distill creates skill from the trajectory
    distill::run(tmp.path(), "tts").unwrap();

    // Next for step 2 should show both the distilled skill and the trajectory
    let code = next::run(tmp.path(), &next::NextArgs { strict: false }).unwrap();
    assert_eq!(code, 0);

    // Verify skill exists
    let s = skill::load_skill(&saga_dir, "tts").unwrap().unwrap();
    assert_eq!(s.distilled_from, 1);
}

#[test]
fn complete_advances_to_existing_planned_step() {
    let tmp = tempdir().unwrap();
    init::run(tmp.path(), "s", "p", false).unwrap();
    let saga_dir = saga::saga_dir(tmp.path());

    // Create step 1 with planned steps 2 and 3
    let args = complete::CompleteArgs {
        summary: Some("setup"),
        next_slug: Some("step1"),
        next_prompt: Some("first"),
        next_context: vec![],
        next_role: "production",
        next_task_type: None,
        planned: vec![
            "step2: do second thing".to_string(),
            "step3: do third thing".to_string(),
        ],
        done: false,
        reward: None,
        actions: None,
        failure_mode: None,
    };
    complete::run(tmp.path(), &args).unwrap();

    // Steps 1, 2, 3 exist. Current is 1.
    let steps = step::list_steps(&saga_dir).unwrap();
    assert_eq!(steps.len(), 3);

    // Complete step 1 -- should advance to existing step 2, not create a duplicate
    let args2 = complete::CompleteArgs {
        summary: Some("did step 1"),
        next_slug: Some("step2-dup"),
        next_prompt: Some("this should be ignored"),
        next_context: vec![],
        next_role: "production",
        next_task_type: None,
        planned: vec![],
        done: false,
        reward: None,
        actions: None,
        failure_mode: None,
    };
    complete::run(tmp.path(), &args2).unwrap();

    // Should still have 3 steps (no duplicate created)
    let steps = step::list_steps(&saga_dir).unwrap();
    assert_eq!(steps.len(), 3);

    // Current step should be 2
    let config = saga::load_saga(tmp.path()).unwrap();
    assert_eq!(config.current_step, 2);

    // Step 2 should be the original planned step, not the duplicate
    let step2_dir = step::find_step_dir(&saga_dir, 2).unwrap();
    let step2 = step::load_step(&step2_dir).unwrap();
    assert_eq!(step2.slug, "step2");
}

#[test]
fn insert_slots_bugfix_between_pending_steps() {
    let tmp = tempdir().unwrap();
    init::run(tmp.path(), "s", "p", false).unwrap();

    // Seed three pending steps via complete+planned.
    let args = complete::CompleteArgs {
        summary: Some("setup"),
        next_slug: Some("feat-a"),
        next_prompt: Some("first"),
        next_context: vec![],
        next_role: "production",
        next_task_type: None,
        planned: vec!["feat-b: second".to_string(), "feat-c: third".to_string()],
        done: false,
        reward: None,
        actions: None,
        failure_mode: None,
    };
    complete::run(tmp.path(), &args).unwrap();

    // Insert a bugfix after step 1 (before feat-b).
    insert::run(
        tmp.path(),
        1,
        "hotfix-crash",
        "Reproduce and fix the crash from issue #42",
        "production",
        None,
    )
    .unwrap();

    let saga_dir = saga::saga_dir(tmp.path());
    let steps = step::list_steps(&saga_dir).unwrap();
    let numbered: Vec<(u32, String)> = steps
        .iter()
        .map(|(_, s)| (s.number, s.slug.clone()))
        .collect();
    assert_eq!(
        numbered,
        vec![
            (1, "feat-a".into()),
            (2, "hotfix-crash".into()),
            (3, "feat-b".into()),
            (4, "feat-c".into()),
        ]
    );

    // Cursor was at 1 (pending feat-a) -- no shift, still 1.
    let cfg = saga::load_saga(tmp.path()).unwrap();
    assert_eq!(cfg.current_step, 1);
}

#[test]
fn insert_preempts_cursor_when_new_step_lands_ahead() {
    let tmp = tempdir().unwrap();
    init::run(tmp.path(), "s", "p", false).unwrap();

    let args = complete::CompleteArgs {
        summary: Some("setup"),
        next_slug: Some("feat-a"),
        next_prompt: Some("first"),
        next_context: vec![],
        next_role: "production",
        next_task_type: None,
        planned: vec!["feat-b: second".to_string()],
        done: false,
        reward: None,
        actions: None,
        failure_mode: None,
    };
    complete::run(tmp.path(), &args).unwrap();

    // Complete step 1 so the cursor advances to 2 (feat-b).
    begin::run(tmp.path()).unwrap();
    let args2 = complete::CompleteArgs {
        summary: Some("done a"),
        next_slug: None,
        next_prompt: None,
        next_context: vec![],
        next_role: "legacy",
        next_task_type: None,
        planned: vec![],
        done: false,
        reward: None,
        actions: None,
        failure_mode: None,
    };
    complete::run(tmp.path(), &args2).unwrap();
    assert_eq!(saga::load_saga(tmp.path()).unwrap().current_step, 2);

    // Insert after 1 -- a blocker lands at position 2, ahead of the cursor.
    // Focus should follow the new step; feat-b shifts to 3 but is no longer
    // the focused slot.
    insert::run(tmp.path(), 1, "hotfix", "fix bug", "production", None).unwrap();

    let cfg = saga::load_saga(tmp.path()).unwrap();
    assert_eq!(cfg.current_step, 2);

    let saga_dir = saga::saga_dir(tmp.path());
    let steps = step::list_steps(&saga_dir).unwrap();
    let numbered: Vec<(u32, String)> = steps
        .iter()
        .map(|(_, s)| (s.number, s.slug.clone()))
        .collect();
    assert_eq!(
        numbered,
        vec![
            (1, "feat-a".into()),
            (2, "hotfix".into()),
            (3, "feat-b".into()),
        ]
    );
}

#[test]
fn insert_queues_behind_cursor_without_touching_focus() {
    let tmp = tempdir().unwrap();
    init::run(tmp.path(), "s", "p", false).unwrap();

    let args = complete::CompleteArgs {
        summary: Some("setup"),
        next_slug: Some("feat-a"),
        next_prompt: Some("first"),
        next_context: vec![],
        next_role: "production",
        next_task_type: None,
        planned: vec!["feat-b: second".to_string()],
        done: false,
        reward: None,
        actions: None,
        failure_mode: None,
    };
    complete::run(tmp.path(), &args).unwrap();
    assert_eq!(saga::load_saga(tmp.path()).unwrap().current_step, 1);

    // Insert after 2 -- new step lands at position 3, behind the cursor.
    // Cursor stays on feat-a at position 1.
    insert::run(tmp.path(), 2, "later", "do later", "production", None).unwrap();

    let cfg = saga::load_saga(tmp.path()).unwrap();
    assert_eq!(cfg.current_step, 1);
}

#[test]
fn reorder_moves_pending_step_forward() {
    let tmp = tempdir().unwrap();
    init::run(tmp.path(), "s", "p", false).unwrap();

    let args = complete::CompleteArgs {
        summary: Some("setup"),
        next_slug: Some("a"),
        next_prompt: Some("first"),
        next_context: vec![],
        next_role: "production",
        next_task_type: None,
        planned: vec![
            "b: second".to_string(),
            "c: third".to_string(),
            "d: fourth".to_string(),
        ],
        done: false,
        reward: None,
        actions: None,
        failure_mode: None,
    };
    complete::run(tmp.path(), &args).unwrap();

    // Move step 2 (b) to position 4 -- c,d shift down, b ends at 4.
    reorder::run(tmp.path(), "2", 4).unwrap();

    let saga_dir = saga::saga_dir(tmp.path());
    let steps = step::list_steps(&saga_dir).unwrap();
    let numbered: Vec<(u32, String)> = steps
        .iter()
        .map(|(_, s)| (s.number, s.slug.clone()))
        .collect();
    assert_eq!(
        numbered,
        vec![
            (1, "a".into()),
            (2, "c".into()),
            (3, "d".into()),
            (4, "b".into()),
        ]
    );
}

#[test]
fn reopen_completed_step_restores_cursor_and_preserves_commits() {
    let tmp = tempdir().unwrap();
    init::run(tmp.path(), "s", "p", false).unwrap();

    let args = complete::CompleteArgs {
        summary: Some("setup"),
        next_slug: Some("step1"),
        next_prompt: Some("do it"),
        next_context: vec![],
        next_role: "production",
        next_task_type: None,
        planned: vec![],
        done: false,
        reward: None,
        actions: None,
        failure_mode: None,
    };
    complete::run(tmp.path(), &args).unwrap();
    begin::run(tmp.path()).unwrap();

    // Hand-record a commit on step 1 as if `complete` had captured HEAD.
    let saga_dir = saga::saga_dir(tmp.path());
    let step_dir = step::find_step_dir(&saga_dir, 1).unwrap();
    let mut step_cfg = step::load_step(&step_dir).unwrap();
    step_cfg
        .commits
        .push("deadbeefdeadbeefdeadbeefdeadbeefdeadbeef".into());
    step::save_step(&step_dir, &step_cfg).unwrap();

    // Complete step 1 with --done so the saga is Completed.
    let args2 = complete::CompleteArgs {
        summary: Some("shipped"),
        next_slug: None,
        next_prompt: None,
        next_context: vec![],
        next_role: "legacy",
        next_task_type: None,
        planned: vec![],
        done: true,
        reward: None,
        actions: None,
        failure_mode: None,
    };
    complete::run(tmp.path(), &args2).unwrap();
    assert_eq!(
        saga::load_saga(tmp.path()).unwrap().status,
        SagaStatus::Completed
    );

    // Bug reported -- reopen step 1.
    reopen::run(tmp.path(), "1").unwrap();

    let saga_cfg = saga::load_saga(tmp.path()).unwrap();
    assert_eq!(saga_cfg.status, SagaStatus::Active);
    assert_eq!(saga_cfg.current_step, 1);

    let step_cfg = step::load_step(&step_dir).unwrap();
    assert_eq!(step_cfg.status, agentrail_core::StepStatus::InProgress);
    assert!(step_cfg.completed_at.is_none());
    // Commits from the original completion are still there.
    assert_eq!(
        step_cfg.commits,
        vec!["deadbeefdeadbeefdeadbeefdeadbeefdeadbeef".to_string()]
    );
}

#[test]
fn reopen_refuses_pending_step() {
    let tmp = tempdir().unwrap();
    init::run(tmp.path(), "s", "p", false).unwrap();

    let args = complete::CompleteArgs {
        summary: Some("setup"),
        next_slug: Some("step1"),
        next_prompt: Some("do it"),
        next_context: vec![],
        next_role: "production",
        next_task_type: None,
        planned: vec![],
        done: false,
        reward: None,
        actions: None,
        failure_mode: None,
    };
    complete::run(tmp.path(), &args).unwrap();

    // Step 1 is Pending -- reopen makes no sense here.
    let err = reopen::run(tmp.path(), "1").unwrap_err();
    assert!(
        err.to_string().contains("only completed or blocked"),
        "{err}"
    );
}

#[test]
fn instructions_status_returns_1_when_no_block_then_0_after_apply() {
    let tmp = tempdir().unwrap();
    std::fs::write(tmp.path().join("CLAUDE.md"), "# Project\n\nlocal notes\n").unwrap();
    std::fs::create_dir_all(tmp.path().join(".agentrail")).unwrap();

    // No block yet -> stale-ish (NoBlock counts as needs-apply).
    let pre = instructions::run(tmp.path(), instructions::Action::Status).unwrap();
    assert_eq!(pre, 1);

    let apply_code = instructions::run(tmp.path(), instructions::Action::Apply).unwrap();
    assert_eq!(apply_code, 0);

    // After apply, status reports up to date.
    let post = instructions::run(tmp.path(), instructions::Action::Status).unwrap();
    assert_eq!(post, 0);

    // Block landed in the file and lock was written.
    let body = std::fs::read_to_string(tmp.path().join("CLAUDE.md")).unwrap();
    assert!(body.contains("agentrail:global:start"));
    assert!(body.contains("Agentrail metadata discipline"));
    assert!(body.contains("local notes"));

    let lock = tmp.path().join(".agentrail/instruction-lock.toml");
    assert!(lock.is_file());
}

#[test]
fn instructions_apply_preserves_local_sections_outside_markers() {
    let tmp = tempdir().unwrap();
    let path = tmp.path().join("AGENTS.md");
    std::fs::write(
        &path,
        "# AGENTS\n\n## Local rules\n\nproject-specific stuff\n",
    )
    .unwrap();
    std::fs::create_dir_all(tmp.path().join(".agentrail")).unwrap();

    instructions::run(tmp.path(), instructions::Action::Apply).unwrap();
    let after = std::fs::read_to_string(&path).unwrap();
    assert!(after.contains("## Local rules"));
    assert!(after.contains("project-specific stuff"));
    assert!(after.contains("agentrail:global:start"));

    // Re-applying with no upstream change is a no-op.
    let before_second = std::fs::read(&path).unwrap();
    instructions::run(tmp.path(), instructions::Action::Apply).unwrap();
    let after_second = std::fs::read(&path).unwrap();
    assert_eq!(before_second, after_second);
}

#[test]
fn instructions_diff_exits_1_when_block_drifts() {
    let tmp = tempdir().unwrap();
    std::fs::write(tmp.path().join("CLAUDE.md"), "# Project\n").unwrap();
    std::fs::create_dir_all(tmp.path().join(".agentrail")).unwrap();
    instructions::run(tmp.path(), instructions::Action::Apply).unwrap();

    // Tamper inside the block.
    let path = tmp.path().join("CLAUDE.md");
    let body = std::fs::read_to_string(&path).unwrap();
    let drifted = body.replace("Git hygiene", "Git hygiene (LOCAL EDIT)");
    std::fs::write(&path, drifted).unwrap();

    let diff_code = instructions::run(tmp.path(), instructions::Action::Diff).unwrap();
    assert_eq!(diff_code, 1, "diff must signal drift via non-zero exit");

    // After re-apply, diff is clean.
    instructions::run(tmp.path(), instructions::Action::Apply).unwrap();
    let clean = instructions::run(tmp.path(), instructions::Action::Diff).unwrap();
    assert_eq!(clean, 0);
}

#[test]
fn instructions_apply_errors_when_no_targets_and_no_profile() {
    let tmp = tempdir().unwrap();
    // No CLAUDE.md, no AGENTS.md, no profile config.
    let err = instructions::run(tmp.path(), instructions::Action::Apply).unwrap_err();
    assert!(err.to_string().contains("No briefing targets"));
}

#[test]
fn next_strict_returns_3_when_briefing_is_stale() {
    let tmp = tempdir().unwrap();
    // Set up an opted-in briefing, then drift it.
    std::fs::write(tmp.path().join("CLAUDE.md"), "# P\n").unwrap();
    instructions::run(tmp.path(), instructions::Action::Apply).unwrap();
    init::run(tmp.path(), "s", "p", false).unwrap();

    // Tamper with the briefing block to force "stale".
    let path = tmp.path().join("CLAUDE.md");
    let body = std::fs::read_to_string(&path).unwrap();
    std::fs::write(&path, body.replace("Git hygiene", "Git hygiene (DRIFT)")).unwrap();

    // Default `next` warns but exits 0 (saga has no current step yet, so 0).
    let warn_code = next::run(tmp.path(), &next::NextArgs { strict: false }).unwrap();
    assert_eq!(warn_code, 0);

    // `--strict` refuses to proceed.
    let strict_code = next::run(tmp.path(), &next::NextArgs { strict: true }).unwrap();
    assert_eq!(strict_code, 3);
}

#[test]
fn next_silent_when_briefing_not_opted_in() {
    let tmp = tempdir().unwrap();
    init::run(tmp.path(), "s", "p", false).unwrap();
    // No instruction-profile.toml, no instruction-lock.toml — the briefing
    // is not wired up. `next` must NOT nag.
    let code = next::run(tmp.path(), &next::NextArgs { strict: true }).unwrap();
    assert_eq!(code, 0);
}

#[test]
fn instructions_profile_add_exclude_writes_config_and_rejects_typos() {
    let tmp = tempdir().unwrap();

    // Show on a bare repo prints defaults without error.
    let code = instructions::run(
        tmp.path(),
        instructions::Action::Profile(instructions::ProfileEdit::Show),
    )
    .unwrap();
    assert_eq!(code, 0);

    // add-exclude with a known fragment writes the file.
    instructions::run(
        tmp.path(),
        instructions::Action::Profile(instructions::ProfileEdit::AddExclude(
            "global/push-discipline.md".to_string(),
        )),
    )
    .unwrap();

    let toml =
        std::fs::read_to_string(tmp.path().join(".agentrail/instruction-profile.toml")).unwrap();
    assert!(toml.contains("exclude"));
    assert!(toml.contains("push-discipline"));

    // Repeating the same add-exclude is idempotent (no duplicate entries).
    instructions::run(
        tmp.path(),
        instructions::Action::Profile(instructions::ProfileEdit::AddExclude(
            "global/push-discipline.md".to_string(),
        )),
    )
    .unwrap();
    let toml2 =
        std::fs::read_to_string(tmp.path().join(".agentrail/instruction-profile.toml")).unwrap();
    assert_eq!(
        toml2.matches("push-discipline").count(),
        1,
        "duplicate add-exclude must be a no-op"
    );

    // rm-exclude removes it.
    instructions::run(
        tmp.path(),
        instructions::Action::Profile(instructions::ProfileEdit::RmExclude(
            "global/push-discipline.md".to_string(),
        )),
    )
    .unwrap();
    let toml3 =
        std::fs::read_to_string(tmp.path().join(".agentrail/instruction-profile.toml")).unwrap();
    assert!(!toml3.contains("push-discipline"));

    // add-exclude with unknown fragment errors with a helpful message.
    let err = instructions::run(
        tmp.path(),
        instructions::Action::Profile(instructions::ProfileEdit::AddExclude(
            "global/does-not-exist.md".to_string(),
        )),
    )
    .unwrap_err();
    assert!(err.to_string().contains("Unknown fragment"));
    assert!(err.to_string().contains("Embedded fragments"));
}

#[test]
fn instructions_profile_set_targets_and_auto_apply() {
    let tmp = tempdir().unwrap();

    instructions::run(
        tmp.path(),
        instructions::Action::Profile(instructions::ProfileEdit::SetTargets(vec![
            "AGENTS.md".to_string(),
        ])),
    )
    .unwrap();
    instructions::run(
        tmp.path(),
        instructions::Action::Profile(instructions::ProfileEdit::AutoApply(true)),
    )
    .unwrap();

    let toml =
        std::fs::read_to_string(tmp.path().join(".agentrail/instruction-profile.toml")).unwrap();
    assert!(toml.contains("targets"));
    assert!(toml.contains("AGENTS.md"));
    assert!(toml.contains("auto_apply"));
    assert!(toml.contains("true"));
}

#[test]
fn instructions_apply_honors_user_profile_exclude() {
    let tmp = tempdir().unwrap();
    let saga = tmp.path().join(".agentrail");
    std::fs::create_dir_all(&saga).unwrap();
    std::fs::write(
        saga.join("instruction-profile.toml"),
        "profile = \"default\"\nexclude = [\"global/push-discipline.md\"]\ntargets = [\"CLAUDE.md\"]\n",
    )
    .unwrap();
    std::fs::write(tmp.path().join("CLAUDE.md"), "# P\n").unwrap();

    let code = instructions::run(tmp.path(), instructions::Action::Apply).unwrap();
    assert_eq!(code, 0);

    let body = std::fs::read_to_string(tmp.path().join("CLAUDE.md")).unwrap();
    assert!(body.contains("Agentrail metadata discipline"));
    assert!(
        !body.contains("Push discipline"),
        "excluded fragment must not appear in stamped block"
    );

    // Status reports up to date — the post-exclude hash matches.
    let status_code = instructions::run(tmp.path(), instructions::Action::Status).unwrap();
    assert_eq!(status_code, 0);

    // Diff is silent (clean).
    let diff_code = instructions::run(tmp.path(), instructions::Action::Diff).unwrap();
    assert_eq!(diff_code, 0);
}

#[test]
fn next_auto_apply_refreshes_block_in_place() {
    let tmp = tempdir().unwrap();
    let saga = tmp.path().join(".agentrail");
    std::fs::create_dir_all(&saga).unwrap();
    std::fs::write(
        saga.join("instruction-profile.toml"),
        "profile = \"default\"\nauto_apply = true\n",
    )
    .unwrap();
    std::fs::write(tmp.path().join("CLAUDE.md"), "# P\n").unwrap();
    init::run(tmp.path(), "s", "p", false).unwrap();

    // Block has not been applied yet; auto_apply should rewrite it.
    let code = next::run(tmp.path(), &next::NextArgs { strict: false }).unwrap();
    assert_eq!(code, 0);

    let body = std::fs::read_to_string(tmp.path().join("CLAUDE.md")).unwrap();
    assert!(body.contains("agentrail:global:start"));

    // A second `next` is silent (block now matches embedded).
    let code2 = next::run(tmp.path(), &next::NextArgs { strict: true }).unwrap();
    assert_eq!(code2, 0);
}

// ---------------------------------------------------------------------------
// rename — retroactive lane namespacing for parallel-branch sagas
// ---------------------------------------------------------------------------

/// Saga with two completed steps and one in-progress, mid-flight.
fn lane_fixture(tmp: &std::path::Path, saga_name: &str, slugs: [&str; 3]) {
    init::run(tmp, saga_name, "plan", false).unwrap();
    complete::run(
        tmp,
        &complete::CompleteArgs {
            summary: None,
            next_slug: Some(slugs[0]),
            next_prompt: Some("p"),
            next_context: vec![],
            next_role: "production",
            next_task_type: None,
            planned: vec![],
            done: false,
            reward: None,
            actions: None,
            failure_mode: None,
        },
    )
    .unwrap();
    for next in [Some(slugs[1]), Some(slugs[2])] {
        begin::run(tmp).unwrap();
        complete::run(
            tmp,
            &complete::CompleteArgs {
                summary: Some("did it"),
                next_slug: next,
                next_prompt: Some("p"),
                next_context: vec![],
                next_role: "production",
                next_task_type: None,
                planned: vec![],
                done: false,
                reward: None,
                actions: None,
                failure_mode: None,
            },
        )
        .unwrap();
    }
    begin::run(tmp).unwrap();
}

#[test]
fn rename_prefix_namespaces_saga_and_every_step() {
    let tmp = tempdir().unwrap();
    lane_fixture(tmp.path(), "perf", ["setup", "bench", "tune"]);

    rename::run(
        tmp.path(),
        rename::Action::Prefix {
            prefix: "rtx5060".to_string(),
            dry_run: false,
            skip_saga: false,
        },
    )
    .unwrap();

    assert_eq!(saga::load_saga(tmp.path()).unwrap().name, "rtx5060-perf");
    let dir = saga::saga_dir(tmp.path());
    let steps = step::list_steps(&dir).unwrap();
    assert_eq!(steps.len(), 3);
    for (path, cfg) in &steps {
        assert!(
            cfg.slug.starts_with("rtx5060-"),
            "slug {} not prefixed",
            cfg.slug
        );
        assert_eq!(
            path.file_name().unwrap().to_string_lossy(),
            format!("{:03}-{}", cfg.number, cfg.slug),
            "directory name must track the slug"
        );
    }
}

#[test]
fn rename_prefix_preserves_completed_steps_history_linkage() {
    let tmp = tempdir().unwrap();
    lane_fixture(tmp.path(), "perf", ["setup", "bench", "tune"]);

    let dir = saga::saga_dir(tmp.path());
    let before: Vec<_> = step::list_steps(&dir)
        .unwrap()
        .into_iter()
        .map(|(_, c)| (c.number, c.status, c.completed_at, c.commits))
        .collect();

    rename::run(
        tmp.path(),
        rename::Action::Prefix {
            prefix: "rtx5060".to_string(),
            dry_run: false,
            skip_saga: false,
        },
    )
    .unwrap();

    let after: Vec<_> = step::list_steps(&dir)
        .unwrap()
        .into_iter()
        .map(|(_, c)| (c.number, c.status, c.completed_at, c.commits))
        .collect();
    assert_eq!(
        before, after,
        "rename must not renumber or disturb status/commits"
    );
    // The cursor still resolves — numbering is untouched, so `next` works.
    assert_eq!(
        next::run(tmp.path(), &next::NextArgs { strict: false }).unwrap(),
        0
    );
}

#[test]
fn rename_prefix_dry_run_changes_nothing() {
    let tmp = tempdir().unwrap();
    lane_fixture(tmp.path(), "perf", ["setup", "bench", "tune"]);

    rename::run(
        tmp.path(),
        rename::Action::Prefix {
            prefix: "rtx5060".to_string(),
            dry_run: true,
            skip_saga: false,
        },
    )
    .unwrap();

    assert_eq!(saga::load_saga(tmp.path()).unwrap().name, "perf");
    let dir = saga::saga_dir(tmp.path());
    assert!(dir.join("steps/001-setup").is_dir());
}

#[test]
fn rename_prefix_is_idempotent_and_covers_steps_added_later() {
    let tmp = tempdir().unwrap();
    lane_fixture(tmp.path(), "perf", ["setup", "bench", "tune"]);
    let args = || rename::Action::Prefix {
        prefix: "rtx5060".to_string(),
        dry_run: false,
        skip_saga: false,
    };

    rename::run(tmp.path(), args()).unwrap();
    rename::run(tmp.path(), args()).unwrap(); // second pass: no-op
    assert_eq!(saga::load_saga(tmp.path()).unwrap().name, "rtx5060-perf");

    // A step added after the rename picks up the prefix on the next pass.
    complete::run(
        tmp.path(),
        &complete::CompleteArgs {
            summary: Some("done"),
            next_slug: Some("profile"),
            next_prompt: Some("p"),
            next_context: vec![],
            next_role: "production",
            next_task_type: None,
            planned: vec![],
            done: false,
            reward: None,
            actions: None,
            failure_mode: None,
        },
    )
    .unwrap();
    rename::run(tmp.path(), args()).unwrap();

    let dir = saga::saga_dir(tmp.path());
    assert!(dir.join("steps/004-rtx5060-profile").is_dir());
    assert_eq!(saga::load_saga(tmp.path()).unwrap().name, "rtx5060-perf");
}

#[test]
fn rename_prefix_skip_saga_leaves_the_name_alone() {
    let tmp = tempdir().unwrap();
    lane_fixture(tmp.path(), "perf", ["setup", "bench", "tune"]);

    rename::run(
        tmp.path(),
        rename::Action::Prefix {
            prefix: "rtx5060".to_string(),
            dry_run: false,
            skip_saga: true,
        },
    )
    .unwrap();

    assert_eq!(saga::load_saga(tmp.path()).unwrap().name, "perf");
    assert!(
        saga::saga_dir(tmp.path())
            .join("steps/001-rtx5060-setup")
            .is_dir()
    );
}

#[test]
fn rename_step_renames_one_slug() {
    let tmp = tempdir().unwrap();
    lane_fixture(tmp.path(), "perf", ["setup", "bench", "tune"]);

    rename::run(
        tmp.path(),
        rename::Action::Step {
            number: 2,
            new_slug: "rtx3060-bench".to_string(),
            dry_run: false,
        },
    )
    .unwrap();

    let dir = saga::saga_dir(tmp.path());
    assert!(dir.join("steps/002-rtx3060-bench").is_dir());
    assert!(!dir.join("steps/002-bench").exists());
    assert!(
        dir.join("steps/001-setup").is_dir(),
        "other steps untouched"
    );
}

#[test]
fn rename_step_rejects_a_slug_that_escapes_the_steps_dir() {
    let tmp = tempdir().unwrap();
    lane_fixture(tmp.path(), "perf", ["setup", "bench", "tune"]);

    for bad in ["../escape", "a/b", ".hidden"] {
        assert!(
            rename::run(
                tmp.path(),
                rename::Action::Step {
                    number: 1,
                    new_slug: bad.to_string(),
                    dry_run: false,
                },
            )
            .is_err(),
            "expected {bad:?} to be rejected"
        );
    }
    assert!(saga::saga_dir(tmp.path()).join("steps/001-setup").is_dir());
}

#[test]
fn rename_saga_renames_only_the_saga() {
    let tmp = tempdir().unwrap();
    lane_fixture(tmp.path(), "perf", ["setup", "bench", "tune"]);

    rename::run(
        tmp.path(),
        rename::Action::Saga {
            name: "rtx3060 perf sweep".to_string(),
        },
    )
    .unwrap();

    assert_eq!(
        saga::load_saga(tmp.path()).unwrap().name,
        "rtx3060 perf sweep"
    );
    assert!(saga::saga_dir(tmp.path()).join("steps/001-setup").is_dir());
}

#[test]
fn rename_prefix_errors_without_a_saga() {
    let tmp = tempdir().unwrap();
    assert!(
        rename::run(
            tmp.path(),
            rename::Action::Prefix {
                prefix: "rtx5060".to_string(),
                dry_run: false,
                skip_saga: false,
            },
        )
        .is_err()
    );
}

/// The whole point: two agents prefix their own lanes, and the union of
/// their step directories — what a git merge produces — has no path
/// collisions even though the step numbers overlap.
#[test]
fn two_prefixed_lanes_produce_no_colliding_step_directories() {
    let mut lanes = Vec::new();
    for (prefix, name) in [("rtx5060", "perf"), ("rtx3060", "perf")] {
        let tmp = tempdir().unwrap();
        lane_fixture(tmp.path(), name, ["setup", "bench", "tune"]);
        rename::run(
            tmp.path(),
            rename::Action::Prefix {
                prefix: prefix.to_string(),
                dry_run: false,
                skip_saga: false,
            },
        )
        .unwrap();

        let dir = saga::saga_dir(tmp.path());
        let names: Vec<String> = step::list_steps(&dir)
            .unwrap()
            .into_iter()
            .map(|(p, _)| p.file_name().unwrap().to_string_lossy().into_owned())
            .collect();
        lanes.push((saga::load_saga(tmp.path()).unwrap().name, names));
    }

    let (name_a, dirs_a) = &lanes[0];
    let (name_b, dirs_b) = &lanes[1];
    assert_ne!(name_a, name_b, "saga names must differ across lanes");
    assert_eq!(dirs_a.len(), 3);
    for a in dirs_a {
        assert!(
            !dirs_b.contains(a),
            "merging both lanes would collide on {a}"
        );
    }
    // Numbers still overlap — that is the documented caveat.
    assert!(dirs_a[0].starts_with("001-") && dirs_b[0].starts_with("001-"));
}
