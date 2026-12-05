//! `sturnus-agent-mcp agent-mcp`: this crate's tests' way of starting the MCP server an agent's command line starts
//! for a job. The program gives the same as `sturnus agent-mcp` (`sturnus_agents::mcp_main`, the one function both
//! run); a crate's tests can start only a program of their own crate, so this one stays for them.

fn main() {
    if std::env::args().nth(1).as_deref() != Some("agent-mcp") {
        eprintln!("usage: sturnus-agent-mcp agent-mcp");
        std::process::exit(2);
    }
    std::process::exit(sturnus_agents::mcp_main());
}
