//! Load runner end-to-end against the in-process test server.

use rustman_core::load::*;
use rustman_core::test_server::TestServer;
use rustman_core::*;
use std::time::Duration;

fn scenario(urls: &[String]) -> Scenario {
    Scenario {
        name: "test".into(),
        requests: urls
            .iter()
            .enumerate()
            .map(|(i, u)| {
                let mut r = Request::new(Method::Get, u.clone());
                r.name = format!("req{i}");
                r
            })
            .collect(),
    }
}

fn options(profile: LoadProfile) -> LoadOptions {
    LoadOptions {
        profile,
        think_time_ms: 0,
        timeout_ms: Some(10_000),
        checks: vec![],
        thresholds: vec![],
    }
}

fn all(check: Check) -> CheckRule {
    CheckRule {
        request_id: None,
        check,
    }
}

fn th(s: &str) -> Threshold {
    Threshold::parse(s).unwrap()
}

async fn run_test(scenario: Scenario, options: LoadOptions) -> LoadSummary {
    let test = LoadTest {
        scenario,
        options,
        vars: VarContext::new(),
        engine: EngineOptions::default(),
    };
    run(test, RunControl::new()).await
}

#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn constant_vus_counts_are_consistent() {
    let server = TestServer::start().await.unwrap();
    let mut o = options(LoadProfile::ConstantVus {
        vus: 5,
        duration_ms: 1500,
    });
    o.think_time_ms = 50;
    o.checks = vec![
        all(Check::StatusEquals { status: 200 }),
        all(Check::BodyContains {
            text: "\"method\"".into(),
        }),
    ];
    o.thresholds = vec![th("error_rate<1%"), th("checks>99%")];
    let s = run_test(scenario(&[server.url("/echo")]), o).await;

    assert!(s.error.is_none(), "{:?}", s.error);
    assert_eq!(s.vus_max, 5);
    assert_eq!(s.requests, s.iterations, "one request per iteration");
    assert_eq!(s.failed, 0);
    assert_eq!(s.steps[0].requests, s.requests);
    assert_eq!(s.steps[0].statuses, vec![(200, s.requests)]);
    assert_eq!(s.checks_passed, 2 * s.requests);
    assert_eq!(s.checks_failed, 0);
    // Each VU sleeps 50 ms per iteration: at most ~30 iterations per VU in 1.5 s.
    assert!(
        s.requests >= 25 && s.requests <= 5 * 31,
        "requests = {}",
        s.requests
    );
    assert!(
        s.duration_secs >= 1.5 && s.duration_secs < 3.0,
        "{}",
        s.duration_secs
    );
    assert!((s.rps - s.requests as f64 / s.duration_secs).abs() < 1e-9);
    assert!(s.data_sent > 0 && s.data_received > 0);
    assert!(
        s.duration.min > 0.0
            && s.duration.min <= s.duration.med
            && s.duration.med <= s.duration.p95
    );
    assert!(s.duration.p95 <= s.duration.p99 && s.duration.p99 <= s.duration.max);
    assert!(s.ttfb.avg <= s.duration.avg);
    assert!(!s.series.is_empty());
    assert!(s.series.iter().all(|p| p.vus == 5), "{:?}", s.series);
    let series_reqs: f64 = {
        let mut prev = 0.0;
        s.series
            .iter()
            .map(|p| {
                let n = p.rps * (p.t - prev);
                prev = p.t;
                n
            })
            .sum()
    };
    assert!(
        (series_reqs - s.requests as f64).abs() < 0.5,
        "series sums to {series_reqs}"
    );
    assert!(s.passed, "{:?}", s.thresholds);
}

#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn fixed_iterations_run_exactly_n_with_errors_and_checks() {
    let server = TestServer::start().await.unwrap();
    let mut o = options(LoadProfile::Iterations {
        vus: 4,
        iterations: 37,
    });
    o.checks = vec![all(Check::StatusEquals { status: 200 })];
    o.thresholds = vec![
        th("error_rate<60%"),
        th("checks>=50%"),
        th("error_rate<10%"),
    ];
    let s = run_test(
        scenario(&[server.url("/echo"), server.url("/status/404")]),
        o,
    )
    .await;

    assert_eq!(s.iterations, 37);
    assert_eq!(s.requests, 74);
    assert_eq!(s.failed, 37);
    assert_eq!(s.error_rate, 50.0);
    assert_eq!(s.vus_max, 4);
    assert_eq!(s.steps[0].statuses, vec![(200, 37)]);
    assert_eq!(s.steps[1].statuses, vec![(404, 37)]);
    assert_eq!(
        (s.steps[0].checks[0].passes, s.steps[0].checks[0].fails),
        (37, 0)
    );
    assert_eq!(
        (s.steps[1].checks[0].passes, s.steps[1].checks[0].fails),
        (0, 37)
    );
    assert_eq!((s.checks_passed, s.checks_failed), (37, 37));
    let passed: Vec<bool> = s.thresholds.iter().map(|t| t.passed).collect();
    assert_eq!(passed, vec![true, true, false]);
    assert!(!s.passed);
    assert_eq!(s.status_label(), "failed");
}

#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn latency_percentiles_reflect_server_delay() {
    let server = TestServer::start().await.unwrap();
    let mut o = options(LoadProfile::Iterations {
        vus: 2,
        iterations: 20,
    });
    o.thresholds = vec![th("p95<50"), th("p(95)<5000"), th("med>=20")];
    let s = run_test(
        scenario(&[server.url("/delay/20"), server.url("/delay/80")]),
        o,
    )
    .await;

    assert_eq!(s.requests, 40);
    let fast = &s.steps[0].duration;
    let slow = &s.steps[1].duration;
    assert!(fast.min >= 20.0 && slow.min >= 80.0, "{fast:?} {slow:?}");
    assert!(fast.med < slow.med);
    assert!(s.duration.min >= 20.0);
    assert!(s.duration.p95 >= 80.0 && s.duration.p99 >= 80.0 && s.duration.max >= 80.0);
    // Half the samples are ~20 ms, half ~80 ms.
    assert!(s.duration.med >= 20.0 && s.duration.med < s.duration.p95);
    assert!(s.duration.avg > fast.avg && s.duration.avg < slow.avg);
    assert!(s.iteration_duration.min >= 100.0);
    let passed: Vec<bool> = s.thresholds.iter().map(|t| t.passed).collect();
    assert_eq!(passed, vec![false, true, true]);
    assert!(!s.passed);
}

#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn ramping_stages_follow_targets() {
    let server = TestServer::start().await.unwrap();
    let mut o = options(LoadProfile::RampingVus {
        start_vus: 0,
        stages: vec![
            Stage {
                duration_ms: 1000,
                target: 4,
            },
            Stage {
                duration_ms: 1000,
                target: 4,
            },
            Stage {
                duration_ms: 1000,
                target: 0,
            },
        ],
    });
    o.think_time_ms = 20;
    let s = run_test(scenario(&[server.url("/echo")]), o).await;

    assert!(s.error.is_none());
    assert_eq!(s.vus_max, 4);
    assert_eq!(s.requests, s.iterations);
    assert_eq!(s.failed, 0);
    assert!(
        s.duration_secs >= 3.0 && s.duration_secs < 4.5,
        "{}",
        s.duration_secs
    );
    let vus: Vec<(f64, u32)> = s.series.iter().map(|p| (p.t, p.vus)).collect();
    // Full load during the plateau, ramped down at the end.
    let plateau = s
        .series
        .iter()
        .find(|p| p.t > 1.5 && p.t < 2.5)
        .expect("plateau point");
    assert_eq!(plateau.vus, 4, "{vus:?}");
    assert!(s.series.last().unwrap().vus <= 1, "{vus:?}");
    assert!(s.series.iter().all(|p| p.vus <= 4));
}

#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn in_flight_iterations_finish_after_the_planned_end() {
    let server = TestServer::start().await.unwrap();
    let o = options(LoadProfile::ConstantVus {
        vus: 2,
        duration_ms: 300,
    });
    let s = run_test(scenario(&[server.url("/delay/700")]), o).await;
    assert_eq!(s.requests, 2);
    assert_eq!(s.failed, 0);
    assert!(s.duration_secs >= 0.7);
    assert!(!s.stopped);
}

#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn stop_ends_the_run_early() {
    let server = TestServer::start().await.unwrap();
    let ctl = RunControl::new();
    let test = LoadTest {
        scenario: scenario(&[server.url("/echo")]),
        options: options(LoadProfile::ConstantVus {
            vus: 3,
            duration_ms: 60_000,
        }),
        vars: VarContext::new(),
        engine: EngineOptions::default(),
    };
    let task = tokio::spawn(run(test, ctl.clone()));
    tokio::time::sleep(Duration::from_millis(400)).await;
    let live = ctl.snapshot().expect("live snapshot");
    assert!(live.requests > 0);
    assert_eq!(ctl.phase(), Phase::Running);
    ctl.stop();
    let s = tokio::time::timeout(Duration::from_secs(5), task)
        .await
        .expect("stops quickly")
        .unwrap();
    assert!(s.stopped);
    assert!(s.duration_secs < 5.0);
    assert!(s.requests >= live.requests);
    assert_eq!(ctl.phase(), Phase::Finished);
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn timeouts_count_as_failed_requests() {
    let server = TestServer::start().await.unwrap();
    let mut o = options(LoadProfile::Iterations {
        vus: 2,
        iterations: 2,
    });
    o.timeout_ms = Some(100);
    o.checks = vec![all(Check::ResponseTimeBelow { ms: 1000 })];
    let s = run_test(scenario(&[server.url("/delay/1000")]), o).await;
    assert_eq!((s.requests, s.failed), (2, 2));
    assert_eq!(
        s.steps[0].errors,
        vec![("Request timed out".to_string(), 2)]
    );
    assert_eq!(s.checks_failed, 2);
}

#[tokio::test]
async fn empty_scenario_is_an_error() {
    let s = run_test(scenario(&[]), options(LoadProfile::default())).await;
    assert!(s.error.is_some());
    assert!(!s.passed);
}

#[test]
fn cli_exits_by_threshold_result() {
    let rt = tokio::runtime::Runtime::new().unwrap();
    let server = rt.block_on(TestServer::start()).unwrap();
    let dir = std::env::temp_dir().join(format!("rustman-cli-test-{}", new_id()));
    std::fs::create_dir_all(&dir).unwrap();
    let mut c = Collection::new("CLI");
    c.variables.push(KeyValue::new("base", server.url("")));
    c.items
        .push(Item::Request(Request::new(Method::Get, "{{base}}/echo")));
    let file = dir.join("c.json");
    std::fs::write(&file, postman::export_collection(&c)).unwrap();
    let html = dir.join("r.html");
    let json = dir.join("r.json");
    let args = |t: &str| -> Vec<String> {
        [
            file.to_str().unwrap(),
            "--vus",
            "2",
            "--iterations",
            "10",
            "--check",
            "status=200",
            "--threshold",
            t,
            "--quiet",
            "--out-json",
            json.to_str().unwrap(),
            "--out-html",
            html.to_str().unwrap(),
        ]
        .iter()
        .map(|s| s.to_string())
        .collect()
    };
    assert_eq!(cli::main(&args("error_rate<1%")), 0);
    let saved: LoadSummary =
        serde_json::from_str(&std::fs::read_to_string(&json).unwrap()).unwrap();
    assert_eq!(
        (saved.requests, saved.iterations, saved.checks_passed),
        (10, 10, 10)
    );
    assert!(std::fs::read_to_string(&html).unwrap().contains("<svg"));
    assert_eq!(cli::main(&args("p95<0.001")), cli::EXIT_THRESHOLDS_FAILED);
    assert_eq!(cli::main(&["missing.json".to_string()]), 1);
    let _ = std::fs::remove_dir_all(dir);
}

mod common;

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn dynamic_variables_are_fresh_per_iteration() {
    let server = TestServer::start().await.unwrap();
    let s = run_test(
        scenario(&[server.url("/echo?id={{$guid}}&n={{$randomInt}}")]),
        options(LoadProfile::Iterations {
            vus: 2,
            iterations: 8,
        }),
    )
    .await;
    assert!(
        s.error.is_none() && s.warnings.is_empty(),
        "{:?} {:?}",
        s.error,
        s.warnings
    );
    assert_eq!(s.requests, 8);
    let paths = server.seen_paths();
    assert_eq!(paths.len(), 8);
    let unique: std::collections::BTreeSet<&String> = paths.iter().collect();
    assert_eq!(unique.len(), 8, "{paths:?}");
    assert!(
        paths
            .iter()
            .all(|p| !p.contains("%7B%7B") && !p.contains("{{")),
        "{paths:?}"
    );
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn load_run_applies_request_settings() {
    let tls = common::TlsServer::start();
    let mut o = options(LoadProfile::Iterations {
        vus: 1,
        iterations: 3,
    });
    o.checks = vec![all(Check::StatusEquals { status: 200 })];
    let run_with = |settings: RequestSettings| {
        let test = LoadTest {
            scenario: scenario(&[tls.url()]),
            options: o.clone(),
            vars: VarContext::new(),
            engine: settings.engine_options(),
        };
        run(test, RunControl::new())
    };
    let strict = run_with(RequestSettings::default()).await;
    assert_eq!(
        (strict.requests, strict.failed),
        (3, 3),
        "self-signed certificate rejected"
    );
    let insecure = run_with(RequestSettings {
        verify_ssl: false,
        ..Default::default()
    })
    .await;
    assert_eq!(
        (insecure.requests, insecure.failed, insecure.checks_passed),
        (3, 0, 3)
    );

    // Redirect settings reach the VUs too.
    let server = TestServer::start().await.unwrap();
    let test = LoadTest {
        scenario: scenario(&[server.url("/redirect")]),
        options: o.clone(),
        vars: VarContext::new(),
        engine: RequestSettings {
            follow_redirects: false,
            ..Default::default()
        }
        .engine_options(),
    };
    let s = run(test, RunControl::new()).await;
    assert_eq!(s.steps[0].statuses, vec![(302, 3)]);
}
