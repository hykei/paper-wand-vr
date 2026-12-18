fn main() {
    #[cfg(not(target_os = "android"))]
    paper_wand_vr::run_desktop();
}
