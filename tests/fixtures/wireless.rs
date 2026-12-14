//! Simulated adb / hdc, records connection state in its own temporary directory.
fn main() {
    let exe = std::env::current_exe().unwrap();
    let state = exe.with_extension("connected");
    let adb = exe.file_stem().unwrap() == "adb";
    let args: Vec<_> = std::env::args().skip(1).collect();
    let args: Vec<_> = args.iter().map(String::as_str).collect();
    match args.as_slice(){
        ["devices"] if adb => {
            println!("List of devices attached\nUSB123\tdevice");
            if let Ok(addr)=std::fs::read_to_string(&state){println!("{addr}\tdevice");}
        }
        ["list","targets"] if !adb=>{
            println!("USB123");
            if let Ok(addr)=std::fs::read_to_string(&state){println!("{addr}");}
        }
        [flag,"USB123","shell","ip","addr"]=>{
            assert_eq!(*flag,if adb {"-s"}else{"-t"});
            println!("1: lo:\n    inet 127.0.0.1/8\n2: wlan0: <UP>\n    inet 192.168.10.2/24");
        }
        ["-s","USB123","shell","getprop","service.adb.tls.port"] if adb=>{
            if exe.with_extension("tls").exists(){println!("37221");}
        }
        ["-s","USB123","tcpip","5555"] if adb=>std::fs::write(exe.with_extension("port"),"5555").unwrap(),
        ["-t","USB123","tmode","port","8710"] if !adb=>std::fs::write(exe.with_extension("port"),"8710").unwrap(),
        ["pair","192.168.10.2:33123"] if adb=>{
            let mut pin=String::new();
            std::io::stdin().read_line(&mut pin).unwrap();
            if pin.trim()=="012345"{println!("Enter pairing code: Successfully paired to 192.168.10.2:33123");}
            else{println!("Failed to pair {pin}");}
        }
        ["mdns","services"] if adb=>println!("List of discovered mdns services\nadb-Test\t_adb-tls-connect._tcp.\t192.168.10.2:37221"),
        ["connect",addr] if adb=>{std::fs::write(state,addr).unwrap();}
        ["tconn",addr] if !adb=>{std::fs::write(state,addr).unwrap();}
        ["disconnect",addr] if adb=>{assert_eq!(std::fs::read_to_string(&state).unwrap(),*addr);std::fs::remove_file(state).unwrap();}
        ["tconn",addr,"-remove"] if !adb=>{assert_eq!(std::fs::read_to_string(&state).unwrap(),*addr);std::fs::remove_file(state).unwrap();}
        _=>panic!("unexpected arguments"),
    }
}
