use std::{fs::File, io::Read};

#[derive(Clone, Copy, PartialEq, Debug)]
pub struct Options {
    pub upper: bool,
    pub numbers: bool,
    pub symbols: bool,
}

impl Default for Options {
    fn default() -> Self {
        Options {
            upper: true,
            numbers: true,
            symbols: true,
        }
    }
}

pub const DEFAULT_LENGTH: usize = 20;

/// Length typed by the user, kept within what is usable.
pub fn length(typed: &str) -> usize {
    typed
        .trim()
        .parse()
        .map_or(DEFAULT_LENGTH, |n: usize| n.clamp(4, 128))
}

/// A number below `limit`, without modulo bias.
fn below(source: &mut File, limit: usize) -> std::io::Result<usize> {
    let limit = limit as u32;
    let fair = u32::MAX - u32::MAX % limit;
    loop {
        let mut bytes = [0; 4];
        source.read_exact(&mut bytes)?;
        let value = u32::from_ne_bytes(bytes);
        if value < fair {
            return Ok((value % limit) as usize);
        }
    }
}

/// A password from the kernel's random source holding every chosen kind of character.
pub fn generate(length: usize, options: Options) -> std::io::Result<String> {
    let mut sets: Vec<&[u8]> = vec![b"abcdefghijkmnopqrstuvwxyz"];
    if options.upper {
        sets.push(b"ABCDEFGHJKLMNPQRSTUVWXYZ");
    }
    if options.numbers {
        sets.push(b"23456789");
    }
    if options.symbols {
        sets.push(b"!@#$%&*()-_=+[]{};:,.?");
    }
    let all = sets.concat();
    let mut source = File::open("/dev/urandom")?;
    loop {
        let mut password = Vec::with_capacity(length);
        for _ in 0..length {
            password.push(all[below(&mut source, all.len())?]);
        }
        if length < sets.len()
            || sets
                .iter()
                .all(|set| password.iter().any(|c| set.contains(c)))
        {
            return Ok(password.into_iter().map(char::from).collect());
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn holds_each_chosen_kind_and_only_those() {
        let password = generate(24, Options::default()).unwrap();
        assert_eq!(password.len(), 24);
        assert!(password.chars().any(|c| c.is_ascii_digit()));
        assert!(password.chars().any(|c| c.is_ascii_punctuation()));
        let plain = Options {
            upper: false,
            numbers: false,
            symbols: false,
        };
        assert!(
            generate(40, plain)
                .unwrap()
                .chars()
                .all(|c| c.is_ascii_lowercase())
        );
        assert_eq!((length(""), length("2"), length("999")), (20, 4, 128));
    }
}
