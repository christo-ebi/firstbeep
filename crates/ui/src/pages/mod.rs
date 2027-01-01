//! One module per page. Pages put components together; what is used on several
//! pages is in `components`.

mod bench;
mod commands;
mod compare;
mod events;
mod interfaces;
mod not_found;
mod packets;
mod recordings;
mod runsheets;
mod scripts;
mod subsystem;
mod telemetry;
mod tests;
mod traffic;

pub use bench::BenchPage;
pub use commands::CommandsPage;
pub use compare::ComparePage;
pub use events::EventsPage;
pub use interfaces::InterfacesPage;
pub use not_found::NotFound;
pub use packets::PacketsPage;
pub use recordings::RecordingsPage;
pub use runsheets::RunsheetsPage;
pub use subsystem::SubsystemPage;
pub use telemetry::TelemetryPage;
pub use tests::TestsPage;
pub use traffic::TrafficPage;
