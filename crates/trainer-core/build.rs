fn main() {
    // The scenarios are embedded in the library, so adding one must rebuild it.
    println!("cargo::rerun-if-changed=../../scenarios");
}
