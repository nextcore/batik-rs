fn main() {
    println!("cargo:rustc-link-search=native=../lib");
    println!("cargo:rustc-link-search=native=/home/max/Documents/github/batik-rs/lib");
    println!("cargo:rustc-link-lib=dylib=batik_bridge");
    println!("cargo:rustc-link-lib=dylib=pakem");
    println!("cargo:rustc-link-arg=-Wl,-rpath,$ORIGIN/../lib");
    println!("cargo:rustc-link-arg=-Wl,-rpath,$ORIGIN/lib");
}
