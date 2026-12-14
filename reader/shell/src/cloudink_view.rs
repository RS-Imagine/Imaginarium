//! Fixed public tab paths and browser-history wire state for the old reader.
const PREFIX: &str = "imaginarium:cloudink-reader:v1:";

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub(super) enum View {
    Home,
    Posts,
    Shorts,
    Archive,
    About,
}

impl View {
    pub(super) const ALL: [Self; 5] = [
        Self::Home,
        Self::Posts,
        Self::Shorts,
        Self::Archive,
        Self::About,
    ];

    pub(super) fn path(self) -> &'static str {
        match self {
            Self::Home => "/",
            Self::Posts => "/post/",
            Self::Shorts => "/shorts/",
            Self::Archive => "/archive/",
            Self::About => "/about/",
        }
    }

    pub(super) fn from_path(path: &str) -> Option<Self> {
        Self::ALL.into_iter().find(|view| view.path() == path)
    }
}

#[derive(Clone, Debug, Eq, PartialEq)]
pub(super) enum Destination {
    Tab(View),
    Article(String),
}

impl Destination {
    pub(super) fn from_path(path: &str) -> Option<Self> {
        if let Some(tab) = View::from_path(path) {
            return Some(Self::Tab(tab));
        }
        let slug = path.strip_prefix("/posts/")?.strip_suffix('/')?;
        ((1..=100).contains(&slug.len())
            && slug
                .bytes()
                .all(|c| c.is_ascii_alphanumeric() || matches!(c, b'-' | b'_')))
        .then(|| Self::Article(path.to_owned()))
    }

    pub(super) fn path(&self) -> &str {
        match self {
            Self::Tab(view) => view.path(),
            Self::Article(path) => path,
        }
    }

    pub(super) fn nav(&self) -> (View, &'static str) {
        match self {
            Self::Tab(view) => (*view, "page"),
            Self::Article(_) => (View::Posts, "location"),
        }
    }
}

#[derive(Clone, Debug, Eq, PartialEq)]
pub(super) struct Entry {
    pub(super) destination: Destination,
    pub(super) keep_root: bool,
}

impl Entry {
    pub(super) fn initial(destination: Destination) -> Self {
        let keep_root = destination == Destination::Tab(View::Home);
        Self {
            destination,
            keep_root,
        }
    }

    pub(super) fn address(&self) -> &str {
        if self.keep_root && matches!(self.destination, Destination::Tab(_)) {
            "/"
        } else {
            self.destination.path()
        }
    }

    pub(super) fn encode(&self) -> String {
        let mode = if self.keep_root {
            "root:"
        } else {
            "canonical:"
        };
        format!("{PREFIX}{mode}{}", self.destination.path())
    }

    pub(super) fn at_address(value: &str, actual_path: &str) -> Option<Self> {
        let (mode, path) = value.strip_prefix(PREFIX)?.split_once(':')?;
        let keep_root = match mode {
            "root" => true,
            "canonical" => false,
            _ => return None,
        };
        let entry = Self {
            destination: Destination::from_path(path)?,
            keep_root,
        };
        (entry.address() == actual_path).then_some(entry)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn history_pairs_only_exact_public_destinations_with_the_intended_address() {
        for view in View::ALL {
            for keep_root in [true, false] {
                let entry = Entry {
                    destination: Destination::Tab(view),
                    keep_root,
                };
                assert_eq!(
                    Entry::at_address(&entry.encode(), entry.address()),
                    Some(entry.clone())
                );
                assert!(Entry::at_address(&entry.encode(), "/posts/deep/").is_none());
            }
        }
        let about_in_root = Entry {
            destination: Destination::Tab(View::About),
            keep_root: true,
        };
        assert_eq!(about_in_root.address(), "/");
        assert!(Entry::at_address(&about_in_root.encode(), "/about/").is_none());
        assert!(Entry::initial(Destination::Tab(View::Home)).keep_root);
        assert!(!Entry::initial(Destination::Tab(View::Posts)).keep_root);
        let deep = Entry {
            destination: Destination::from_path("/posts/One_Title/").unwrap(),
            keep_root: true,
        };
        assert_eq!(deep.address(), "/posts/One_Title/");
        assert_eq!(
            Entry::at_address(&deep.encode(), deep.address()),
            Some(deep.clone())
        );
        assert!(Entry::at_address(&deep.encode(), "/").is_none());
        assert_eq!(deep.destination.nav(), (View::Posts, "location"));
        for rejected in [
            "/post",
            "/posts/",
            "/posts/a",
            "/posts/%2F/",
            "/shorts/#note:One",
            "/shorts/?author=someone",
            "/about/?foo=1",
            "https://other.example/",
        ] {
            assert!(Destination::from_path(rejected).is_none());
            assert!(Entry::at_address(&format!("{PREFIX}root:{rejected}"), "/").is_none());
        }
    }
}
