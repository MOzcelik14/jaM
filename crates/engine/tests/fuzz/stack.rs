//! Stack depth of what the interface thread asks of the engine. A command runs below whatever
//! the interface has on the stack when it asks, on a main thread that has 1 MiB on Windows, and a
//! stack that overflows ends the process with no failing test named. So commands of every kind,
//! every file format through its decoder (with the tables a decoder builds the first time it
//! runs) and files nested deeper than a parser should follow are run here on a thread with a
//! small stack and a telling name: what outgrows it kills this test, by that name. (Measured when
//! this was written: some 150 KB, 130 of them for a parameter the fuzzer nests 300 deep, which
//! is let go level by level. No parser of ours lets more than 128 levels through, which take 45;
//! opening and importing the files takes 24, and the first MP3 decoded another 20.)

use super::*;

/// Half the stack of the smallest main thread we run on.
const STACK: usize = 512 * 1024;

#[test]
fn commands_files_and_renders_fit_a_small_stack() {
    let work = || {
        let mut found: Vec<String> = [Start::Large, Start::Demo].into_iter().flat_map(|from| fuzz(from, 300, 150)).collect();
        let mut s = Session::default();
        let mut rng = Rng(7);
        for (name, bytes) in seeds() {
            let path = root().join("seeds").join(name);
            let ext = name.rsplit('.').next();
            // Whether it decodes is another test's business: here it only has to come back.
            let _ = jam_audiofile::decode(bytes, ext);
            let command = match ext {
                Some("loopproj") => "file.open",
                Some("zip") => "file.openZip",
                Some("mid") => "file.importMidi",
                Some("loopmix") => continue,
                _ => "file.importSample",
            };
            let outcome = caught(|| s.execute(command, &json!({"path": path.to_string_lossy()})));
            found.extend(outcome.err().map(|panic| format!("{command} {name} panicked: {panic}")));
            found.extend(sound(&s).and_then(|()| sound_render(&s, &mut rng)).err().map(|what| format!("after {command} {name}: {what}")));
        }
        let nested = root().join("out").join("stack-nested.loopproj");
        for text in ["[".repeat(200_000), r#"{"channels":[{"plugin":{"params":"#.repeat(50_000)] {
            std::fs::write(&nested, text).unwrap();
            found.extend(s.execute("file.open", &json!({"path": nested.to_string_lossy()})).ok().map(|_| "a file nested without end opened".to_string()));
        }
        found
    };
    let thread = std::thread::Builder::new().name("commands and files on a 512 KB stack".into()).stack_size(STACK);
    report(thread.spawn(work).unwrap().join().unwrap());
}
