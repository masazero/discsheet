/// AccurateRip Drive Read Offset database (curated common optical drives in Japan & worldwide).
/// Specific model identifiers MUST appear before generic vendor fallbacks!
/// Matches substrings against Win32 STORAGE_DEVICE_DESCRIPTOR Vendor + Product ID.
pub fn lookup_drive_offset(model_name: &str) -> (i32, bool) {
    let upper = model_name.to_uppercase();
    let table: &[(&str, i32)] = &[
        // --- Specific Pioneer models ---
        ("DVR-108", 48),
        ("DVR-109", 48),
        ("DVR-110", 48),
        ("DVR-111", 48),
        ("DVR-112", 48),
        ("DVR-115", 6),
        ("DVR-116", 6),
        ("DVR-117", 6),
        ("DVR-118", 6),
        ("BDR-XD", 667),
        ("BDR-XS", 667),
        ("BDR-S0", 667),
        ("BDR-S1", 667),
        ("BDR-20", 667),
        ("BDR-21", 667),
        ("BDR-X1", 667),
        ("DVR-S2", 667),
        ("DVR-21", 667),
        ("DVR-22", 667),
        // --- Specific HL-DT-ST (LG / Hitachi-LG) exceptions (legacy models) ---
        ("GCE-8525", 667),
        ("GCC-4521", 667),
        ("GDR-8163", 102),
        ("GSA-4163", 667),
        ("GSA-4167", 667),
        // --- Modern HL-DT-ST / LG drives (almost all +6 samples in AccurateRip DB) ---
        ("BU40N", 6),
        ("BU50N", 6),
        ("BP50NB", 6),
        ("BP60NB", 6),
        ("GP60", 6),
        ("GP65", 6),
        ("GP70", 6),
        ("GP95", 6),
        ("BH14NS", 6),
        ("BH16NS", 6),
        ("WH14NS", 6),
        ("WH16NS", 6),
        ("GH24NS", 6),
        ("GH22NS", 6),
        ("GUD0N", 6),
        ("GUD1N", 6),
        ("GU90N", 6),
        ("GTB0N", 6),
        ("HL-DT-ST", 6),
        // --- ASUS ---
        ("BW-16D1", 6),
        ("DRW-24", 6),
        ("SDRW-08", 6),
        ("SBC-06", 6),
        ("ASUS", 6),
        // --- Panasonic / Matshita (common in slim USB & laptop drives) ---
        ("UJ-260", 102),
        ("UJ-272", 102),
        ("UJ272", 102),
        ("UJ-240", 102),
        ("UJ-235", 102),
        ("UJ-8", 102),
        ("MATSHITA", 102),
        // --- Lite-On / PLDS / Slimtype / ATAPI ---
        ("IHAS", 6),
        ("EBDU", 6),
        ("PLDS", 6),
        ("SLIMTYPE", 6),
        ("ATAPI", 6),
        ("LITE-ON", 6),
        // --- Plextor ---
        ("PX-716", 30),
        ("PX-755", 30),
        ("PX-760", 30),
        ("PX-891", 6),
        ("PLEXTOR", 30),
        // --- Sony / Optiarc / NEC ---
        ("OPTIARC", 48),
        ("SONY", 48),
        ("_NEC", 48),
        // --- TEAC ---
        ("DW-224", 6),
        ("DV-W28", 6),
        ("TEAC", 6),
        // --- Samsung / TSSTcorp ---
        ("TSSTCORP", 6),
        // --- Apple SuperDrive ---
        ("SUPERDRIVE", 102),
        ("APPLE", 102),
        // --- Generic Pioneer fallback ---
        ("PIONEER", 667),
        // --- Buffalo / Logitec / I-O DATA generic fallback ---
        ("BUFFALO", 6),
        ("LOGITEC", 6),
    ];

    for (needle, offset) in table {
        if upper.contains(needle) {
            return (*offset, true);
        }
    }
    (0, false)
}
