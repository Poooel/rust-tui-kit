//! Decides whether an SSH target is this machine, so that a tool can run its commands
//! without SSH.

use std::collections::HashSet;
use std::net::{IpAddr, Ipv4Addr, Ipv6Addr, ToSocketAddrs};
use std::process::Command;
use std::time::Duration;

use nix::errno::Errno;
use nix::ifaddrs::getifaddrs;
use nix::unistd::{User, geteuid, gethostname};
use thiserror::Error;

use crate::process::{self, ProcessError, RunOptions};

const RESOLVE_TIMEOUT: Duration = Duration::from_secs(5);
const DEFAULT_SSH_PORT: u16 = 22;

/// How a tool runs commands on a host.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum HostAccess {
    Local,
    Ssh,
}

impl HostAccess {
    /// The access to target. It is Local only when the SSH configuration of target proves
    /// that it is this machine: the same user, port 22, no proxy, and a name or an address
    /// of this machine. Without a local identity, it is always Ssh.
    pub fn resolve(target: &str, local: Option<&LocalIdentity>) -> Result<Self, ResolveError> {
        Ok(ssh_parameters(target)?.access(local))
    }
}

#[derive(Debug, Error)]
pub enum ResolveError {
    #[error("could not resolve SSH configuration for {target}: {source}")]
    Run {
        target: String,
        #[source]
        source: ProcessError,
    },

    #[error("ssh -G failed for {target}: {detail}")]
    Exit { target: String, detail: String },

    #[error("ssh -G returned invalid configuration for {target}: {detail}")]
    Invalid { target: String, detail: String },
}

#[derive(Debug, Error)]
pub enum IdentityError {
    #[error("the current user has no passwd entry")]
    UnknownUser,

    #[error("could not read the local identity: {0}")]
    System(#[from] Errno),
}

/// The user, the names and the addresses of this machine.
#[derive(Clone, Debug, Eq, PartialEq)]
pub struct LocalIdentity {
    user: String,
    names: HashSet<String>,
    addresses: HashSet<IpAddr>,
}

#[derive(Clone, Debug, Eq, PartialEq)]
struct SshParameters {
    hostname: String,
    user: String,
    port: u16,
    proxy_jump: Option<String>,
    proxy_command: Option<String>,
}

impl LocalIdentity {
    pub fn read() -> Result<Self, IdentityError> {
        let user = User::from_uid(geteuid())?
            .ok_or(IdentityError::UnknownUser)?
            .name;
        let hostname = normalized_name(&gethostname()?.to_string_lossy());

        let mut addresses = HashSet::from([
            IpAddr::V4(Ipv4Addr::LOCALHOST),
            IpAddr::V6(Ipv6Addr::LOCALHOST),
        ]);
        for address in getifaddrs()?.filter_map(|interface| interface.address) {
            if let Some(inet) = address.as_sockaddr_in() {
                addresses.insert(IpAddr::V4(inet.ip()));
            } else if let Some(inet6) = address.as_sockaddr_in6() {
                addresses.insert(IpAddr::V6(inet6.ip()));
            }
        }
        if let Ok(resolved) = (hostname.as_str(), 0).to_socket_addrs() {
            addresses.extend(resolved.map(|address| address.ip()));
        }

        Ok(Self {
            user,
            names: HashSet::from([hostname]),
            addresses,
        })
    }
}

fn ssh_parameters(target: &str) -> Result<SshParameters, ResolveError> {
    let output = process::run(
        Command::new("ssh").args(["-G", "--", target]),
        RESOLVE_TIMEOUT,
        RunOptions::default(),
    )
    .map_err(|source| ResolveError::Run {
        target: target.to_owned(),
        source,
    })?;
    if !output.status.success() {
        return Err(ResolveError::Exit {
            target: target.to_owned(),
            detail: output.detail(),
        });
    }
    SshParameters::parse(&String::from_utf8_lossy(&output.stdout)).map_err(|detail| {
        ResolveError::Invalid {
            target: target.to_owned(),
            detail,
        }
    })
}

impl SshParameters {
    fn parse(contents: &str) -> Result<Self, String> {
        let mut hostname = None;
        let mut user = None;
        let mut port = None;
        let mut proxy_jump = None;
        let mut proxy_command = None;

        for line in contents.lines() {
            let Some((key, value)) = line.split_once(char::is_whitespace) else {
                continue;
            };
            let value = value.trim();
            match key {
                "hostname" => hostname = Some(value.to_owned()),
                "user" => user = Some(value.to_owned()),
                "port" => {
                    port = Some(
                        value
                            .parse::<u16>()
                            .map_err(|error| format!("invalid port {value}: {error}"))?,
                    );
                }
                "proxyjump" if value != "none" => proxy_jump = Some(value.to_owned()),
                "proxycommand" if value != "none" => proxy_command = Some(value.to_owned()),
                _ => {}
            }
        }

        Ok(Self {
            hostname: hostname.ok_or_else(|| "missing hostname".to_owned())?,
            user: user.ok_or_else(|| "missing user".to_owned())?,
            port: port.ok_or_else(|| "missing port".to_owned())?,
            proxy_jump,
            proxy_command,
        })
    }

    fn is_local(&self, local: &LocalIdentity) -> bool {
        if self.user != local.user
            || self.port != DEFAULT_SSH_PORT
            || self.proxy_jump.is_some()
            || self.proxy_command.is_some()
        {
            return false;
        }

        let normalized = normalized_name(&self.hostname);
        if local.names.contains(&normalized) || normalized == "localhost" {
            return true;
        }
        if let Ok(ip) = self.hostname.parse::<IpAddr>() {
            return local.addresses.contains(&ip);
        }
        (self.hostname.as_str(), self.port)
            .to_socket_addrs()
            .map(|addresses| {
                addresses
                    .map(|address| address.ip())
                    .any(|ip| local.addresses.contains(&ip))
            })
            .unwrap_or(false)
    }

    fn access(&self, local: Option<&LocalIdentity>) -> HostAccess {
        if local.is_some_and(|local| self.is_local(local)) {
            HostAccess::Local
        } else {
            HostAccess::Ssh
        }
    }
}

fn normalized_name(name: &str) -> String {
    name.trim_end_matches('.').to_ascii_lowercase()
}

#[cfg(test)]
mod tests {
    use super::*;

    fn local() -> LocalIdentity {
        LocalIdentity {
            user: "paul".to_owned(),
            names: HashSet::from(["server-a".to_owned(), "server-a.example".to_owned()]),
            addresses: HashSet::from([
                "127.0.0.1".parse().unwrap(),
                "::1".parse().unwrap(),
                "192.0.2.10".parse().unwrap(),
            ]),
        }
    }

    fn parameters() -> SshParameters {
        SshParameters {
            hostname: "server-a".to_owned(),
            user: "paul".to_owned(),
            port: 22,
            proxy_jump: None,
            proxy_command: None,
        }
    }

    #[test]
    fn parses_ssh_g_output() {
        let parameters = SshParameters::parse(
            "host server-a\nhostname server-a.example\nuser paul\nport 22\nproxyjump none\nproxycommand none\n",
        )
        .unwrap();

        assert_eq!(parameters.hostname, "server-a.example");
        assert_eq!(parameters.user, "paul");
        assert_eq!(parameters.port, 22);
    }

    #[test]
    fn recognizes_local_hostname() {
        assert!(parameters().is_local(&local()));
    }

    #[test]
    fn recognizes_local_interface_address() {
        let parameters = SshParameters {
            hostname: "192.0.2.10".to_owned(),
            ..parameters()
        };
        assert!(parameters.is_local(&local()));
    }

    #[test]
    fn keeps_a_different_user_remote() {
        let parameters = SshParameters {
            user: "root".to_owned(),
            ..parameters()
        };
        assert!(!parameters.is_local(&local()));
    }

    #[test]
    fn keeps_a_proxy_target_remote() {
        let parameters = SshParameters {
            proxy_jump: Some("gateway".to_owned()),
            ..parameters()
        };
        assert!(!parameters.is_local(&local()));
    }

    #[test]
    fn keeps_an_alternate_port_remote() {
        let parameters = SshParameters {
            port: 2222,
            ..parameters()
        };
        assert!(!parameters.is_local(&local()));
    }

    #[test]
    fn keeps_a_host_remote_when_local_identity_is_unavailable() {
        assert_eq!(parameters().access(None), HostAccess::Ssh);
    }

    #[test]
    fn reads_the_identity_of_this_machine() {
        let identity = LocalIdentity::read().unwrap();
        let parameters = SshParameters {
            hostname: "127.0.0.1".to_owned(),
            user: identity.user.clone(),
            ..parameters()
        };

        assert_eq!(parameters.access(Some(&identity)), HostAccess::Local);
    }
}
