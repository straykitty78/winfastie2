use super::core::{run_command, AppResult};

pub fn enable_service(service: &str) -> AppResult<()> {
    let args = vec![
        "systemctl".into(),
        "enable".into(),
        "--now".into(),
        service.into(),
    ];
    run_command(&args, true)
}
