/// AccurateRip Drive Read Offset database (curated common optical drives in Japan & worldwide).
/// Matches substrings against Win32 STORAGE_DEVICE_DESCRIPTOR Vendor + Product ID.
pub fn lookup_drive_offset(model_name: &str) -> (i32, bool) {
    let upper = model_name.to_uppercase();
    let table: &[(&str, i32)] = &[
        // Pioneer (very popular in Japan: BDR-XD08, BDR-S13J, BDR-212, DVR-219, etc.)
        ("PIONEER", 667),
        // HL-DT-ST / LG / Buffalo / I-O DATA (OEM LG)
        ("HL-DT-ST", 667),
        ("GP65", 6),
        ("BH16NS", 6),
        ("WH16NS", 6),
        ("WH14NS", 6),
        // ASUS
        ("ASUS", 6),
        ("DRW-24", 6),
        ("BW-16D1", 6),
        ("SDRW-08", 6),
        // Panasonic / Matshita (common in Buffalo/Logitec slim USB drives)
        ("MATSHITA", 102),
        ("UJ-260", 102),
        ("UJ-272", 102),
        ("UJ272", 102),
        ("BU40N", 6),
        // Lite-On / ATAPI / Plextor newer
        ("ATAPI", 6),
        ("LITE-ON", 6),
        ("IHAS", 6),
        ("PLEXTOR", 30),
        // Sony / Optiarc / NEC
        ("OPTIARC", 48),
        ("SONY", 48),
        ("_NEC", 48),
        // TEAC
        ("TEAC", 6),
        // Samsung / TSSTcorp
        ("TSSTCORP", 6),
        // Apple SuperDrive
        ("SUPERDRIVE", 102),
        ("APPLE", 102),
        // Buffalo / Logitec / I-O DATA generic fallback
        ("BUFFALO", 667),
        ("LOGITEC", 6),
    ];

    for (needle, offset) in table {
        if upper.contains(needle) {
            return (*offset, true);
        }
    }
    (0, false)
}
