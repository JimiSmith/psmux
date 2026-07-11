// Issue #450 repro harness: does the Ctrl+C console-borrow dance doom the
// NEXT spawned shell?
//
// Field evidence (pane_debug.log, 16:44 repro): the only console borrow in
// the window was send_ctrl_c_event against pane 1's shell, 1.8s BEFORE the
// victim pane was cold-spawned; the victim's pwsh then FailFasted
// (0x80131623, "The handle is invalid" on its first console-input read)
// ~3s after spawn while its conhost was still alive.  Hypothesis: the
// FreeConsole/AttachConsole/GenerateConsoleCtrlEvent cycle leaves this
// process's console state in a condition that corrupts the console
// attachment of the next ConPTY child it spawns.
//
// This harness is probabilistic (the field failure is sporadic), so it runs
// several rounds at several dance->spawn gaps and reports per-round results
// instead of asserting on the first survivor.  Run manually:
//
//   cargo test --bin psmux ctrlc_dance -- --ignored --nocapture
//
// A FailFast exit (0x80131623) of shell B in any round is a deterministic
// conviction of the dance; all-survive across many rounds is evidence
// against it.

use super::*;

fn dance_test_app() -> AppState {
    let mut app = AppState::new("issue450_dance_test".to_string());
    app.warm_enabled = true;
    app.last_window_area = ratatui::prelude::Rect { x: 0, y: 0, width: 100, height: 30 };
    app
}

/// Wait until the shell has produced some output (prompt underway) or the
/// timeout lapses — enough for pwsh to be interactive-ish like pane 1 was.
fn wait_for_output(wp: &crate::types::WarmPane, timeout: Duration) {
    let deadline = Instant::now() + timeout;
    while Instant::now() < deadline {
        if wp.data_version.load(std::sync::atomic::Ordering::Acquire) > 0 {
            return;
        }
        thread::sleep(Duration::from_millis(50));
    }
}

#[test]
#[ignore] // manual #450 repro harness — spawns real pwsh repeatedly, slow
fn ctrl_c_dance_then_fresh_shell_survives() {
    let pty = native_pty_system();
    let mut app = dance_test_app();
    // Gap between the dance against shell A and the spawn of shell B,
    // bracketing the 1.8s observed in the field.
    let gaps_ms: [u64; 4] = [200, 800, 1800, 3000];
    let mut failures: Vec<String> = Vec::new();

    for round in 0..12 {
        let gap = gaps_ms[round % gaps_ms.len()];

        // Shell A: the dance target (stands in for pane 1).
        let mut a = spawn_warm_pane(&*pty, &mut app).expect("spawn shell A");
        wait_for_output(&a, Duration::from_secs(10));
        // Give A's profile a moment so it is at/near an interactive read,
        // like a real pane the user Ctrl+C's into.
        thread::sleep(Duration::from_millis(1500));
        let a_pid = a.child_pid.expect("shell A pid");

        // The suspect: inject Ctrl+C into A via the console-borrow dance.
        let danced = crate::platform::mouse_inject::send_ctrl_c_event(a_pid, false);
        println!("round {round}: danced on A pid={a_pid} (delivered={danced}), gap {gap}ms");

        thread::sleep(Duration::from_millis(gap));

        // Shell B: the potential victim (stands in for pane 4).
        let mut b = spawn_warm_pane(&*pty, &mut app).expect("spawn shell B");
        let b_pid = b.child_pid;

        // Watch B across the window in which field victims die (~3s after
        // spawn, at the first console-input read post-profile).
        let deadline = Instant::now() + Duration::from_secs(8);
        let mut b_exit: Option<portable_pty::ExitStatus> = None;
        while Instant::now() < deadline {
            match b.child.try_wait() {
                Ok(Some(status)) => { b_exit = Some(status); break; }
                Ok(None) => thread::sleep(Duration::from_millis(100)),
                Err(e) => { failures.push(format!("round {round}: try_wait error on B: {e}")); break; }
            }
        }
        match b_exit {
            Some(status) => {
                let code = status.exit_code();
                let tail = crate::debug_log::ring_tail(&b.output_ring, 1024);
                failures.push(format!(
                    "round {round}: shell B pid={b_pid:?} DIED after dance(gap {gap}ms): exit code {code} (0x{code:08X}); last output: {tail}"));
                println!("round {round}: B DIED exit 0x{code:08X}");
            }
            None => println!("round {round}: B survived 8s"),
        }

        a.child.kill().ok();
        b.child.kill().ok();
    }

    assert!(
        failures.is_empty(),
        "#450 dance repro: {} of 12 rounds killed the next shell:\n{}",
        failures.len(),
        failures.join("\n")
    );
}
