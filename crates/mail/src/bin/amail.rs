//! `amail`: the command line of the mailbox the agents' sessions share. The final program calls the same function when
//! it is started by this name.

fn main() {
    std::process::exit(sturnus_mail::cli::program(
        std::env::args().skip(1).collect(),
    ));
}
