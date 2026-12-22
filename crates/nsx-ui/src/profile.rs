use super::*;

#[test]
#[ignore = "manual release timing on synthetic text"]
fn editing_profile() {
    let fixture = "NoteStackX • alpha beta gamma delta abcdefghijklmnopqrstuvwxyz 0123456789 🦀\n"
        .repeat(20_000);
    let mut times = vec![vec![]; 5];
    for run in 0..12 {
        let start = Instant::now();
        let mut app = boot(None, false);
        let boot_time = start.elapsed();
        let start = Instant::now();
        paste(&mut app, &fixture);
        send(&mut app, Msg::Tick);
        let paste_time = start.elapsed();
        let start = Instant::now();
        edit(&mut app, ed::Edit::Insert('X'));
        let initial = start.elapsed();
        let start = Instant::now();
        for _ in 0..99 {
            edit(&mut app, ed::Edit::Insert('X'));
        }
        let typing = start.elapsed();
        let start = Instant::now();
        let snapshot = app.tab().snapshot();
        let capture = start.elapsed();
        assert_eq!(snapshot.text, format!("{fixture}{}", "X".repeat(100)));
        if run > 1 {
            for (values, time) in times
                .iter_mut()
                .zip([boot_time, paste_time, initial, typing, capture])
            {
                values.push(time.as_micros());
            }
        }
    }
    for (mut values, stage) in times.into_iter().zip([
        "empty app",
        "paste+stats",
        "first edit",
        "99 more",
        "snapshot",
    ]) {
        values.sort();
        println!(
            "{stage} us, median {}, max {}",
            (values[4] + values[5]) / 2,
            values[9]
        );
    }
}
