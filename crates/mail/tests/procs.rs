//! The process helpers (base::procs) against the Python's, on live processes: this test's own and those above it.
//! Read only: nothing is signalled or started but the Python that reads them.

mod common;

use sturnus_base::procs;

#[test]
fn processes_are_read_as_the_python_reads_them() {
    if !common::has("python3") {
        return;
    }
    let me = std::process::id() as i64;
    let mut pids: Vec<i64> = vec![me];
    pids.extend(procs::ancestors(Some(me)).iter().map(|x| x.0));
    pids.push(1); // (one not this user's, on macOS: only its name and parent)
    let script = format!(
        r#"
import importlib.machinery, importlib.util, json, sys
loader = importlib.machinery.SourceFileLoader('amail', {amail:?})
A = importlib.util.module_from_spec(importlib.util.spec_from_loader('amail', loader))
loader.exec_module(A)
out = {{}}
for pid in {pids:?}:
    p = A.proc(pid)
    out[str(pid)] = {{'proc': list(p) if p else None, 'args': A.proc_args(pid), 'env': A.proc_env(pid), 'cwd': A.proc_cwd(pid),
                      'exe': A.proc_exe(pid), 'ancestors': [list(x) for x in A.ancestors(pid)],
                      'agent': A.is_agent(pid, (p or [''])[0]), 'headless': A.headless('claude', pid)}}
out['all'] = sorted(A.pids())
print(json.dumps(out))
"#,
        amail = common::reference().join("amail").to_string_lossy(),
        pids = pids
    );
    let s = common::Sealed::new();
    let out = s.command("python3").args(["-c", &script]).output().unwrap();
    assert!(
        out.status.success(),
        "{}",
        String::from_utf8_lossy(&out.stderr)
    );
    let py: serde_json::Value = serde_json::from_slice(&out.stdout).unwrap();
    for pid in &pids {
        let p = &py[pid.to_string()];
        let ours = procs::proc(*pid);
        match (ours.as_ref(), p["proc"].as_array()) {
            (Some((name, ppid, start)), Some(theirs)) => {
                assert_eq!(name, theirs[0].as_str().unwrap(), "name of {pid}");
                assert_eq!(*ppid, theirs[1].as_i64().unwrap(), "parent of {pid}");
                assert!(
                    (start - theirs[2].as_f64().unwrap()).abs() < 1e-6,
                    "start of {pid}"
                );
            }
            (None, None) => {}
            (a, b) => panic!("proc({pid}): {a:?} against {b:?}"),
        }
        let args = procs::proc_args(*pid);
        assert!(
            serde_json::json!(args) == p["args"],
            "the command line of {pid} differs"
        );
        // (an environment can hold what is not to be printed: only the names of what differs are said)
        let env: std::collections::BTreeMap<_, _> = procs::proc_env(*pid).into_iter().collect();
        let theirs = p["env"].as_object().cloned().unwrap_or_default();
        let differ: Vec<&String> = env
            .keys()
            .chain(theirs.keys())
            .filter(|k| env.get(*k).map(|v| serde_json::json!(v)) != theirs.get(*k).cloned())
            .collect();
        assert!(
            differ.is_empty(),
            "environment of {pid} differs in {differ:?}"
        );
        assert_eq!(
            serde_json::json!(procs::proc_cwd(*pid)),
            p["cwd"],
            "folder of {pid}"
        );
        assert_eq!(
            serde_json::json!(procs::proc_exe(*pid)),
            p["exe"],
            "program of {pid}"
        );
        let up: Vec<serde_json::Value> = procs::ancestors(Some(*pid))
            .into_iter()
            .map(|(a, b)| serde_json::json!([a, b]))
            .collect();
        assert_eq!(serde_json::json!(up), p["ancestors"], "ancestors of {pid}");
        let name = ours.map(|x| x.0).unwrap_or_default();
        assert_eq!(
            serde_json::json!(procs::is_agent(*pid, &name)),
            p["agent"],
            "is_agent({pid})"
        );
        assert_eq!(
            serde_json::json!(procs::headless("claude", Some(*pid))),
            p["headless"],
            "headless({pid})"
        );
    }
    // (the list of every process: those that came and went between the two readings aside, the same)
    let theirs: std::collections::BTreeSet<i64> = py["all"]
        .as_array()
        .unwrap()
        .iter()
        .filter_map(|x| x.as_i64())
        .collect();
    let ours: std::collections::BTreeSet<i64> = procs::pids().into_iter().collect();
    let differ = theirs.symmetric_difference(&ours).count();
    // (on a machine with a handful of processes, a container, the one or two that came or went are more than a
    // twentieth: so many are let be whatever the count)
    assert!(
        differ <= 2 || differ * 20 < theirs.len(),
        "{differ} of {} differ",
        theirs.len()
    );
    assert!(ours.contains(&1) || !procs::MAC);
}
