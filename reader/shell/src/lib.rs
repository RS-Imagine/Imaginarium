//! State of a single enhanced root document. No routing or history storage.
#[cfg(target_arch = "wasm32")]
mod browser;

#[cfg(target_arch = "wasm32")]
mod model {
    pub const PATHS: [&str; 4] = ["/", "/articles/", "/shorts/", "/about/"];

    #[derive(Default)]
    pub struct Views {
        pub current: usize,
        pending: Option<(u64, usize)>,
        generation: u64,
    }

    impl Views {
        // Re-selecting the displayed view cancels even an already resolved response.
        pub fn request(&mut self, next: usize) -> Option<u64> {
            self.generation += 1;
            self.pending = (next != self.current).then_some((self.generation, next));
            self.pending.map(|(id, _)| id)
        }

        pub fn take(&mut self, id: u64) -> Option<usize> {
            let (active, next) = self.pending?;
            if active != id {
                return None;
            }
            self.pending = None;
            Some(next)
        }
    }

    pub fn destination(path: &str) -> Option<usize> {
        PATHS.iter().position(|p| *p == path)
    }
}
