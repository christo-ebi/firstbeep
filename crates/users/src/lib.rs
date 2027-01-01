//! Who may use a server, and what they may do.
//!
//! - `role`: what each role allows. The only place that knows
//! - `file`: the users file, which `firstbeep user` writes and the server reads
//! - `password`: turns passwords into what may be kept, and checks them
//! - `token`: secrets that programs give each other
//! - `private`: writes files that nobody else can read

mod file;
mod password;
mod private;
mod role;
mod token;

pub use file::{User, Users, check_name};
pub use password::{Kept, SHORTEST, waste_time};
pub use private::write as write_private;
pub use role::Role;
pub use token::{fingerprint, new_token};
