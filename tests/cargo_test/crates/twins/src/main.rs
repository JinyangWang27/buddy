fn main() {}

#[cfg(test)]
mod tests {
    #[test]
    fn is_fine() {}

    #[test]
    fn main_leaves() {
        std::process::exit(101);
    }
}
