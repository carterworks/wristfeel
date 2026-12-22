use std::process;

pub fn stop(problem: &str) -> ! {
    println!("FAIL: sdl test: {problem}");
    process::exit(1)
}

#[derive(Default)]
pub struct Cases {
    count: usize,
    failures: usize,
}

impl Cases {
    pub fn check(&mut self, name: &str, is_right: bool, details: &str) {
        self.count += 1;
        self.failures += usize::from(!is_right);
        let verdict = if is_right { "ok" } else { "NOT OK" };
        println!("case {name}: {verdict} - {details}");
    }

    /// The exit status: 0 when every case was right.
    pub fn finish(&self) -> u8 {
        println!("{} of {} cases failed", self.failures, self.count);
        u8::from(self.failures > 0 || self.count == 0)
    }
}
