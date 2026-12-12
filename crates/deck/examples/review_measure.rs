//! Local microbenchmarks for the review. Only writes to temporary SQLite databases.
//! cargo run --release --locked -p sturnus-deck --example review_measure

use serde_json::json;
use std::hint::black_box;
use std::time::Instant;
use sturnus_deck::web::{Answer, Req};
use sturnus_store::Book;

fn median_ms(samples: usize, mut measure: impl FnMut()) -> f64 {
    let mut times: Vec<_> = (0..samples)
        .map(|_| {
            let start = Instant::now();
            measure();
            start.elapsed().as_secs_f64() * 1000.0
        })
        .collect();
    times.sort_by(f64::total_cmp);
    times[samples / 2]
}

fn plans() {
    for size in [10, 100, 300] {
        let tmp = tempfile::tempdir().unwrap();
        let book = Book::new(Some(&tmp.path().join("bench.db"))).unwrap();
        book.tx(|c| {
            // Benchmark the old schema in this disposable database only.
            c.execute("DROP INDEX plan_runs_plan_at", [])?;
            for n in 0..size {
                let pid = format!("p{n}");
                c.execute(
                    "INSERT INTO plans (id,title,prompt,kind,folder,every,made)
                     VALUES (?1,'demo','task','codex','/tmp','hours 1',0)",
                    [&pid],
                )?;
                for k in 0..40 {
                    c.execute(
                        "INSERT INTO plan_runs (plan,kept,at) VALUES (?1,'demo',?2)",
                        rusqlite::params![pid, k],
                    )?;
                }
            }
            Ok(())
        })
        .unwrap();
        let expected = book.plans().unwrap();
        for index in [false, true] {
            if index {
                book.tx(|c| {
                    c.execute("CREATE INDEX runs_idx ON plan_runs(plan, at DESC)", [])?;
                    Ok(())
                })
                .unwrap();
            }
            assert_eq!(book.plans().unwrap(), expected);
            let ms = median_ms(11, || {
                black_box(book.plans().unwrap());
            });
            println!("plans={size} index={index} median={ms:.2} ms");
        }
    }
}

fn state() {
    for n in [100, 1000] {
        let sessions: Vec<_> = (0..n).map(|i| json!({
            "name": format!("session-{i}"),
            "state": "idle",
            "summary": "This is a somewhat long description that goes on for a while. ".repeat(5),
            "loc": {"mux":"tmux", "session":"tmux:demo", "pane":"%1"},
            "id": i
        })).collect();
        let obj = json!({"sessions": sessions,"at":30});
        let map = obj.as_object().unwrap();
        let ans = Answer::json_apart(&Req::default(), map, "at");
        let req = Req::new(
            "GET",
            "/api/state",
            "127.0.0.1",
            &[("If-None-Match", ans.header("ETag").unwrap())],
        );
        assert_eq!(Answer::json_apart(&req, map, "at").status, 304);
        let ms = median_ms(101, || {
            black_box(Answer::json_apart(&req, map, "at"));
        });
        let cached = sturnus_deck::web::answer::JsonSnapshot::new(map, "at");
        assert_eq!(
            cached.answer(&req, &[]),
            Answer::json_apart(&req, map, "at")
        );
        let reused = median_ms(101, || {
            black_box(cached.answer(&req, &[]));
        });
        println!(
            "state={} bytes 304 median={ms:.3} ms reused={reused:.6} ms",
            ans.body.len()
        );
    }
}

fn history() {
    for size in [100, 1000, 5000] {
        let tmp = tempfile::tempdir().unwrap();
        let book = Book::new(Some(&tmp.path().join("bench.db"))).unwrap();
        book.tx(|c| {
            for n in 0..size {
                let pid = format!("session{n}");
                c.execute(
                    "INSERT INTO kept (id, title, kind, made, at, state)
                     VALUES (?1,'review','codex',0,0,'stopped')",
                    [&pid],
                )?;
                for k in 1..=2 {
                    c.execute(
                        "INSERT INTO segs(kept,n,kind,conv,began) VALUES (?1,?2,'codex',?3,100)",
                        rusqlite::params![pid, k, format!("conv{n}-{k}")],
                    )?;
                    c.execute(
                        "INSERT INTO terms(kept,n,began,ended) VALUES (?1,?2,200,300)",
                        rusqlite::params![pid, k],
                    )?;
                }
            }
            Ok(())
        })
        .unwrap();
        let ms = median_ms(11, || assert_eq!(book.all().unwrap().len(), size));
        let view = median_ms(11, || assert_eq!(book.view_rows().unwrap().len(), size));
        println!("sessions={size} Book::all median={ms:.3} ms view_rows={view:.3} ms");
    }
}

fn offsets() {
    for size in [100, 1000] {
        let tmp = tempfile::tempdir().unwrap();
        let book = Book::new(Some(&tmp.path().join("bench.db"))).unwrap();
        let names: Vec<_> = (0..size)
            .map(|n| format!("/tmp/demo/history/{n}.jsonl"))
            .collect();
        book.tx(|c| {
            for p in &names {
                c.execute(
                    "INSERT INTO reads (path, off, kept, seg, clipped, v) VALUES (?1,500,'demo',1,0,6)",
                    [p],
                )?;
            }
            Ok(())
        }).unwrap();
        for batched in [false, true] {
            let ms = median_ms(11, || {
                let total: i64 = if batched {
                    let map = book.readings().unwrap();
                    names.iter().map(|p| map[p]["off"].as_i64().unwrap()).sum()
                } else {
                    names
                        .iter()
                        .map(|p| book.reading(p).unwrap().unwrap()["off"].as_i64().unwrap())
                        .sum()
                };
                assert_eq!(total, 500 * size);
            });
            println!("paths={size} batched={batched} median={ms:.3} ms");
        }
    }
}

fn main() {
    plans();
    state();
    history();
    offsets();
}
