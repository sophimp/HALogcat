//! Stand-in CLI for the optional connector smoke test. It fails on unexpected argv.
fn main() {
    let exe = std::env::current_exe().unwrap();
    let args: Vec<_> = std::env::args().skip(1).collect();
    match exe.file_stem().unwrap().to_str().unwrap() {
        "idevice_id" => {
            assert_eq!(args, ["-l"]);
            println!("AA-001\nBB-002");
        }
        "idevicesyslog" => {
            assert_eq!(args, ["-u", "BB-002", "--no-colors", "-x"]);
            println!("Dec 14 10:00:00.123456 Runner(Flutter)[1023] <Notice>: flutter: sample");
            println!("Dec 14 10:00:01 SpringBoard[1024] <Warning>: other");
        }
        "flutter" if args == ["devices", "--machine"] => {
            println!(
                r#"[{{"id":"AA-001","targetPlatform":"ios"}},{{"id":"BB-002","targetPlatform":"android-arm64"}}]"#
            );
        }
        "flutter" => {
            assert_eq!(args, ["-d", "BB-002", "logs"]);
            println!("I/flutter ( 1023): sample");
            println!("E/AndroidRuntime( 1024): other");
        }
        _ => panic!("unexpected connector name"),
    }
}
