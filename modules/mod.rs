// Starts the application window and connects it to the core application.
pub mod gui;
// System-wide hardware and operating-system information.
pub mod hardware;

// Launches the optional Win11Debloat tool in a visible PowerShell window.
pub mod debloat;

// Starts Winget installations and collects their output.
pub mod winget;
