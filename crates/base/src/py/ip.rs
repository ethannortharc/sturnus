//! Addresses by number as `ipaddress` reads and judges them (Python 3.9's: four decimal octets with no leading
//! zero, or eight hextets with one `::` and an IPv4 tail, a `%zone` after an IPv6 one).

/// `ipaddress.ip_address(s)`: an IPv4 or IPv6 address.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Ip {
    /// 4 or 6.
    pub version: u8,
    pub int: u128,
    /// The zone of an IPv6 address (`%…`), as written.
    pub scope: Option<String>,
}

/// (the networks named in `ipaddress`, as (version, first, prefix length))
pub type Net = (u8, u128, u32);

impl Ip {
    /// `ipaddress.ip_address(s)`; None where it raises ValueError.
    pub fn parse(s: &str) -> Option<Ip> {
        if let Some(int) = v4(s) {
            return Some(Ip {
                version: 4,
                int: int.into(),
                scope: None,
            });
        }
        if s.contains('/') {
            return None;
        }
        let (addr, scope) = match s.split_once('%') {
            Some((a, z)) if !z.is_empty() && !z.contains('%') => (a, Some(z.to_string())),
            Some(_) => return None,
            None => (s, None),
        };
        Some(Ip {
            version: 6,
            int: v6(addr)?,
            scope,
        })
    }

    /// `ip in network`: of the same version, and within it.
    pub fn within(&self, net: Net) -> bool {
        let bits = if net.0 == 4 { 32 } else { 128 };
        self.version == net.0
            && (net.2 == 0 || (self.int >> (bits - net.2)) == (net.1 >> (bits - net.2)))
    }

    pub fn is_loopback(&self) -> bool {
        if self.version == 4 {
            self.within((4, 0x7f00_0000, 8))
        } else {
            self.int == 1
        }
    }

    pub fn is_link_local(&self) -> bool {
        if self.version == 4 {
            self.within((4, 0xa9fe_0000, 16))
        } else {
            self.within((6, 0xfe80 << 112, 10))
        }
    }

    /// `ipv4_mapped`: the IPv4 address an IPv6 one of the form `::ffff:a.b.c.d` stands for.
    pub fn ipv4_mapped(&self) -> Option<Ip> {
        (self.version == 6 && (self.int >> 32) == 0xffff).then_some(Ip {
            version: 4,
            int: self.int & 0xffff_ffff,
            scope: None,
        })
    }
}

/// `ipaddress.ip_network(s)` of a network written as Python's constants write them ('10.0.0.0/8'): (version, first,
/// prefix length).
pub fn net(s: &str) -> Net {
    let (a, n) = s.split_once('/').expect("a network as address/length");
    let ip = Ip::parse(a).expect("a network's address");
    (ip.version, ip.int, n.parse().expect("a network's length"))
}

/// (`IPv4Address._ip_int_from_string`)
fn v4(s: &str) -> Option<u32> {
    let octets: Vec<&str> = s.split('.').collect();
    if s.is_empty() || octets.len() != 4 {
        return None;
    }
    let mut n = 0u32;
    for o in octets {
        // (only ASCII digits; three at most; no leading zero, as glibc's inet_pton)
        if o.is_empty()
            || !o.bytes().all(|b| b.is_ascii_digit())
            || o.len() > 3
            || (o != "0" && o.starts_with('0'))
        {
            return None;
        }
        let v: u32 = o.parse().ok()?;
        if v > 255 {
            return None;
        }
        n = n << 8 | v;
    }
    Some(n)
}

/// (`IPv6Address._ip_int_from_string`)
fn v6(s: &str) -> Option<u128> {
    if s.is_empty() {
        return None;
    }
    let mut parts: Vec<String> = s.split(':').map(str::to_string).collect();
    if parts.len() < 3 {
        return None;
    }
    if parts.last()?.contains('.') {
        let tail = v4(&parts.pop()?)?;
        parts.push(format!("{:x}", (tail >> 16) & 0xffff));
        parts.push(format!("{:x}", tail & 0xffff));
    }
    if parts.len() > 9 {
        return None;
    }
    let mut skip = None;
    for (i, p) in parts.iter().enumerate().take(parts.len() - 1).skip(1) {
        if p.is_empty() {
            if skip.is_some() {
                return None;
            }
            skip = Some(i);
        }
    }
    let (hi, lo, skipped) = match skip {
        Some(i) => {
            let (mut hi, mut lo) = (i, parts.len() - i - 1);
            if parts[0].is_empty() {
                hi -= 1;
                if hi > 0 {
                    return None;
                }
            }
            if parts[parts.len() - 1].is_empty() {
                lo -= 1;
                if lo > 0 {
                    return None;
                }
            }
            let skipped = 8i64 - (hi + lo) as i64;
            if skipped < 1 {
                return None;
            }
            (hi, lo, skipped as u32)
        }
        None => {
            if parts.len() != 8 || parts[0].is_empty() || parts[7].is_empty() {
                return None;
            }
            (8, 0, 0)
        }
    };
    let hextet = |h: &str| -> Option<u128> {
        if !h.bytes().all(|b| b.is_ascii_hexdigit()) || h.len() > 4 {
            return None;
        }
        u128::from_str_radix(h, 16).ok()
    };
    let mut n: u128 = 0;
    for p in &parts[..hi] {
        n = n << 16 | hextet(p)?;
    }
    n = n.checked_shl(16 * skipped).unwrap_or(0);
    for p in &parts[parts.len() - lo..] {
        n = n << 16 | hextet(p)?;
    }
    Some(n)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn an_address_is_read_and_judged_as_ipaddress_does() {
        let ip = |s: &str| Ip::parse(s);
        assert_eq!(ip("127.0.0.1").map(|i| i.is_loopback()), Some(true));
        assert_eq!(ip("127.000.0.1"), None);
        assert_eq!(ip("::1").map(|i| i.is_loopback()), Some(true));
        assert_eq!(
            ip("::ffff:8.8.8.8")
                .and_then(|i| i.ipv4_mapped())
                .map(|i| i.int),
            Some(0x0808_0808)
        );
        assert_eq!(
            ip("fe80::1%en0").map(|i| (i.is_link_local(), i.scope)),
            Some((true, Some("en0".into())))
        );
        assert_eq!(ip("1::2::3"), None);
        assert!(ip("10.1.2.3").unwrap().within(net("10.0.0.0/8")));
        assert!(!ip("::a01:203").unwrap().within(net("10.0.0.0/8")));
    }
}
