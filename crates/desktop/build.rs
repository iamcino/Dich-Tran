fn main() {
    println!("cargo:rerun-if-changed=../../assets/brand/Dich-Tran-Men-Su.ico");
    #[cfg(windows)]
    {
        let mut resource = winresource::WindowsResource::new();
        resource.set_icon("../../assets/brand/Dich-Tran-Men-Su.ico");
        resource.set("ProductName", "Dịch Trận - Sở Hà Hán Giới");
        resource.set("FileDescription", "Dịch Trận");
        resource.set("CompanyName", "Cino");
        resource.compile().expect("embed Windows icon");
    }
}
