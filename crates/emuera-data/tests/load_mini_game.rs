use emuera_core::{
    Config, DiagnosticSink, RenameMap, ReplaceConfig, UseLanguage, encode_era_str,
};
use emuera_data::{
    CharacterData, ConstantData, CsvNameTable, GameBase, UserDefScope, UserDefinedVarDef,
    VariableCode, VariableData,
};
use std::fs;
use std::path::{Path, PathBuf};
use std::time::{SystemTime, UNIX_EPOCH};

fn temp_game_dir(name: &str) -> PathBuf {
    let nanos = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .unwrap()
        .as_nanos();
    let dir = std::env::temp_dir().join(format!("emuera_mini_{name}_{nanos}"));
    std::fs::create_dir_all(dir.join("csv")).unwrap();
    std::fs::create_dir_all(dir.join("erb")).unwrap();
    dir
}

#[test]
fn load_full_mini_game_and_verify_data_layer() {
    let dir = temp_game_dir("full");
    let csv = dir.join("csv");

    // _fixed.config (Shift_JIS)
    std::fs::write(
        csv.join("_fixed.config"),
        encode_era_str(
            "大文字小文字の違いを無視する:YES\r\n_Rename.csvを利用する:YES\r\nCALLNAMEが空文字列の時にNAMEを代入する:YES\r\n",
            false,
            UseLanguage::Japanese,
        ),
    )
    .unwrap();

    // _Replace.csv (Shift_JIS)
    std::fs::write(
        csv.join("_Replace.csv"),
        encode_era_str(
            "お金の単位,G\r\nRELATIONの初期値,100\r\nPBANDの初期値,7\r\n",
            false,
            UseLanguage::Japanese,
        ),
    )
    .unwrap();

    // _Rename.csv (Shift_JIS)
    std::fs::write(
        csv.join("_Rename.csv"),
        encode_era_str("500,GOLD_BONUS\r\n", false, UseLanguage::Japanese),
    )
    .unwrap();

    // GAMEBASE.CSV (Shift_JIS)
    std::fs::write(
        csv.join("GAMEBASE.CSV"),
        encode_era_str(
            "コード,12345\r\nバージョン,1050\r\nタイトル,テストバリアント\r\n作者,テスト作者\r\n製作年,2026\r\n",
            false,
            UseLanguage::Japanese,
        ),
    )
    .unwrap();

    // VariableSize.CSV (sync ABL & ABLNAME; forbid E; sync CDFLAG from CDFLAGNAME1/2)
    std::fs::write(
        csv.join("VariableSize.CSV"),
        encode_era_str(
            "ABLNAME,120\r\nTALENT,1500\r\nE,-1\r\nCDFLAGNAME1,120\r\nCDFLAGNAME2,150\r\n",
            false,
            UseLanguage::Japanese,
        ),
    )
    .unwrap();

    // ABL.CSV, TALENT.CSV, ITEM.CSV, STR.CSV
    std::fs::write(
        csv.join("ABL.CSV"),
        encode_era_str("0,技巧\r\n1,感覚\r\n", false, UseLanguage::Japanese),
    )
    .unwrap();
    std::fs::write(
        csv.join("TALENT.CSV"),
        encode_era_str("10,勇敢\r\n", false, UseLanguage::Japanese),
    )
    .unwrap();
    std::fs::write(
        csv.join("ITEM.CSV"),
        encode_era_str("0,回復薬,250\r\n", false, UseLanguage::Japanese),
    )
    .unwrap();
    std::fs::write(
        csv.join("STR.CSV"),
        encode_era_str("0,初期文字列\r\n", false, UseLanguage::Japanese),
    )
    .unwrap();

    // Chara0.csv (Shift_JIS, includes v16 ISASSI ignore, empty CALLNAME -> CompatiCALLNAME fallback)
    std::fs::write(
        csv.join("Chara0.csv"),
        encode_era_str(
            "番号,0\r\n名前,アリス\r\nあだ名,アリ\r\n主人の呼び方,マスター\r\n助手,1\r\n基礎,0,1000\r\n能力,技巧,3\r\n素質,勇敢,1\r\n",
            false,
            UseLanguage::Japanese,
        ),
    )
    .unwrap();

    // Chara1.csv (UTF-8 with BOM, SP character via CFLAG:0 = 1)
    let mut chara1 = vec![0xEF, 0xBB, 0xBF];
    chara1.extend_from_slice(
        "NO,1\r\nNAME,ボブ♥\r\nCALLNAME,ボブちゃん\r\nCFLAG,0,1\r\n相性,0,150\r\n".as_bytes(),
    );
    std::fs::write(csv.join("Chara1.csv"), chara1).unwrap();

    // Chara99.csvX (v14: must be ignored because extension length > 4)
    std::fs::write(csv.join("Chara99.csvX"), b"NO,99\r\nNAME,Ignored\r\n").unwrap();

    let mut diag = DiagnosticSink::new(1, false);
    let config = Config::load_from_dir(&dir, &csv, false, &mut diag).unwrap();
    assert!(config.compati_callname);
    assert!(config.use_rename_file);

    let mut replace = ReplaceConfig::default();
    replace
        .load_from_file(&csv.join("_Replace.csv"), config.use_language, &mut diag)
        .unwrap();
    assert_eq!(replace.money_label, "G");
    assert_eq!(replace.relation_def, 100);
    assert_eq!(replace.pband_def, 7);

    let rename = RenameMap::load_from_file(&csv.join("_Rename.csv"), config.use_language).unwrap();
    assert_eq!(rename.get("[[GOLD_BONUS]]"), Some("500"));

    let gb = GameBase::load_from_csv(&csv.join("GAMEBASE.CSV"), &config, &mut diag).unwrap();
    assert_eq!(gb.unique_code, 12345);
    assert_eq!(gb.version_text(), "1.05");
    assert_eq!(gb.window_title, "テストバリアント 1.05");

    let constant = ConstantData::load_data(&csv, &config, &mut diag).unwrap();
    assert!(!diag.has_warnings(), "unexpected warnings: {:?}", diag.warnings());

    // VariableSize verification
    assert_eq!(constant.max_data_list[CsvNameTable::Abl as usize], 120);
    assert_eq!(
        constant.character_int_array_length[VariableCode::ABL.slot_index()],
        120
    );
    assert_eq!(
        constant.character_int_array_length[VariableCode::TALENT.slot_index()],
        1500
    );
    assert_eq!(
        constant.variable_int_array_length[VariableCode::E.slot_index()],
        0
    );
    assert_eq!(
        constant.character_int_array_2d_length[VariableCode::CDFLAG.slot_index()],
        (120, 150)
    );

    // Character templates
    assert_eq!(constant.character_templates.len(), 2);
    let t0 = constant.get_character_template(0).unwrap();
    assert_eq!(t0.name.as_deref(), Some("アリス"));
    assert_eq!(t0.callname.as_deref(), Some("アリス")); // CompatiCALLNAME
    assert_eq!(t0.abl.get(&0), Some(&3));
    assert_eq!(t0.talent.get(&10), Some(&1));

    let t1 = constant.get_character_template(1).unwrap();
    assert_eq!(t1.name.as_deref(), Some("ボブ♥"));
    assert!(t1.is_sp_chara);

    // v23: GETNUM-style (index = -1) keyword lookup for NICKNAME and MASTERNAME
    assert_eq!(
        constant.keyword_to_int(VariableCode::NICKNAME, "アリ", -1).unwrap(),
        0
    );
    assert_eq!(
        constant
            .keyword_to_int(VariableCode::MASTERNAME, "マスター", -1)
            .unwrap(),
        0
    );
    assert!(constant.keyword_to_int(VariableCode::NICKNAME, "アリ", 0).is_err());
    assert_eq!(
        constant
            .keyword_to_int(VariableCode::ABL, "感覚", 1)
            .unwrap(),
        1
    );

    // VariableData & CharacterData defaults
    let mut var_data = VariableData::new(gb, &constant, &replace);
    assert_eq!(var_data.int_1d(VariableCode::ASSI)[0], -1);
    assert_eq!(var_data.int_1d(VariableCode::TARGET)[0], 1);
    assert_eq!(var_data.int_1d(VariableCode::PBAND)[0], 7);
    assert_eq!(var_data.int_1d(VariableCode::EJAC)[0], 10000);
    assert_eq!(var_data.int_1d(VariableCode::ITEMPRICE)[0], 250);
    assert_eq!(
        var_data.str_1d(VariableCode::STR)[0].as_deref(),
        Some("初期文字列")
    );

    var_data.user_def_chara_defs.push(UserDefinedVarDef {
        name: "CUSTOM_CD".to_string(),
        is_str: false,
        is_savedata: false,
        is_global: false,
        is_const: false,
        is_ref: false,
        chara_data: true,
        scope: UserDefScope::Static,
        lengths: vec![4],
        default_int: vec![],
        default_str: vec![],
    });
    let idx = var_data
        .add_character_from_template(0, &constant, &replace)
        .unwrap();
    let ch: &CharacterData = &var_data.characters[idx];
    assert_eq!(ch.data_integer_array[VariableCode::BASE.slot_index()][0], 1000);
    assert_eq!(
        ch.data_integer_array[VariableCode::MAXBASE.slot_index()][0],
        1000
    );
    assert_eq!(
        ch.data_integer_array[VariableCode::RELATION.slot_index()][0],
        100
    );

    // v8: deep_clone clones user_def_vars independently
    let mut cloned = ch.deep_clone();
    if let emuera_data::UserDefCharaArray::Int1D(ref mut v) = cloned.user_def_vars[0] {
        v[0] = 777;
    }
    if let emuera_data::UserDefCharaArray::Int1D(ref v) = ch.user_def_vars[0] {
        assert_eq!(v[0], 0);
    }

    let _ = std::fs::remove_dir_all(&dir);
}

#[test]
fn extended_csv_tables_and_gamebase() {
    let dir = temp_game_dir("extended_csv");
    for (file, content) in [
        ("GAMEBASE.CSV", "バージョン名,Preview\nバージョン情報URL,https://example.org/\n"),
        ("VariableSize.CSV", "COUNT,-1\nDAY,200\n"),
        ("DAY.CSV", "2,Monday\n"),
        ("TIME.CSV", "2,Morning\n"),
        ("MONEY.CSV", "2,Coin\n"),
        ("TALENT.CSV", "1,Canonical\n2,Other\n"),
        ("tAlEnT.AlS", "1, Alias \n1,Another\n2,Canonical\n"),
    ] {
        fs::write(dir.join(file), format!("\u{feff}{content}")).unwrap();
    }

    let config = Config::default();
    let mut diag = DiagnosticSink::new(1, false);
    let game = GameBase::load_from_csv(&dir.join("GAMEBASE.CSV"), &config, &mut diag).unwrap();
    assert_eq!(game.version_name, "Preview");
    assert_eq!(game.url, "https://example.org/");
    let data = ConstantData::load_data(&dir, &config, &mut diag).unwrap();
    assert!(!diag.has_warnings(), "{:?}", diag.warnings());
    assert!(VariableCode::COUNT.can_forbid());
    assert!(VariableCode::COUNT.is_savedata());
    assert_eq!(data.variable_int_array_length[VariableCode::COUNT.slot_index()], 0);
    for (code, name_code, label, length) in [
        (VariableCode::DAY, VariableCode::DAYNAME, "Monday", 200),
        (VariableCode::TIME, VariableCode::TIMENAME, "Morning", 1000),
        (VariableCode::MONEY, VariableCode::MONEYNAME, "Coin", 1000),
    ] {
        let table = CsvNameTable::from_var_code(name_code).unwrap();
        let names = data.csv_name_list(table);
        assert_eq!(names.len(), length);
        assert_eq!(names[2].as_deref(), Some(label));
        assert_eq!(data.try_keyword_to_int(code, label, 0), Some(2));
    }
    for label in ["Canonical", "Alias", "Another"] {
        assert_eq!(data.try_keyword_to_int(VariableCode::TALENT, label, 1), Some(1));
    }
    assert_eq!(data.csv_name_list(CsvNameTable::Talent)[1].as_deref(), Some("Canonical"));
    fs::remove_dir_all(dir).unwrap();
}

#[test]
fn erd_dimension_lookup_and_diagnostics() {
    let dir = temp_game_dir("erd");
    let csv = dir.join("CSV");
    let erb = dir.join("ERB");
    fs::create_dir_all(&csv).unwrap();
    fs::create_dir_all(&erb).unwrap();
    fs::write(csv.join("Single.csv"), "1,First\n1,Second\n3,TooFar\n").unwrap();
    fs::write(erb.join("Single.ERD"), "1,Third\n").unwrap();
    fs::write(erb.join("Single@1.ERD"), "0,Ignored\n").unwrap();
    fs::write(csv.join("Grid.csv"), "0,Ignored\n").unwrap();
    fs::write(erb.join("Grid@1.ERD"), "0,Row\n").unwrap();
    fs::write(erb.join("Grid@2.ERD"), "1,Column\n").unwrap();
    fs::write(erb.join("Cube@3.ERD"), "1,Depth\n").unwrap();
    fs::write(erb.join("COLUMNDIV@2.ERD"), "1,WIDTH\n").unwrap();

    let vars: &[(&str, &[usize], bool)] = &[
        ("SINGLE", &[2], false),
        ("GRID", &[1, 2], false),
        ("CUBE", &[1, 1, 2], false),
        ("COLUMNDIV", &[1, 2], true),
    ];
    let config = Config { use_erd: true, ic_variable: true, ..Config::default() };
    let mut diag = DiagnosticSink::new(1, false);
    let mut data = ConstantData::new();
    data.load_erd_data(&csv, &erb, vars, &config, &mut diag).unwrap();
    assert_eq!(diag.warnings().len(), 1);
    assert!(format!("{:?}", diag.warnings()).contains("3は配列の範囲外です"));
    for key in ["first", "SECOND", "third"] {
        assert_eq!(data.erd_keyword_to_int("Single", 1, key), Some(1));
    }
    assert_eq!(data.erd_int_to_name("single", 1, 1), Some("First"));
    assert_eq!(data.erd_keyword_to_int("grid", 1, "row"), Some(0));
    assert_eq!(data.erd_keyword_to_int("grid", 2, "column"), Some(1));
    assert_eq!(data.erd_keyword_to_int("cube", 3, "depth"), Some(1));
    assert!(data.is_erd_defined("columndiv", "width"));
    assert_eq!(data.erd_int_to_name("COLUMNDIV", 1, 1), None);
    assert!(data.is_any_erd_identifier("WIDTH"));
    assert!(!data.is_any_erd_identifier("Ignored"));
    assert!(!data.is_any_erd_identifier("TooFar"));

    fs::write(erb.join("Single.ERD"), "0,FIRST\n").unwrap();
    let error = data.load_erd_data(&csv, &erb, vars, &config, &mut diag).unwrap_err();
    assert!(error.to_string().contains("ERD変数SINGLEの識別子\"FIRST\"が重複定義されています"));

    let config = Config { ic_variable: false, ..config };
    data.load_erd_data(&csv, &erb, &[("Single", &[2], false)], &config, &mut diag).unwrap();
    assert_eq!(data.erd_keyword_to_int("Single", 1, "FIRST"), Some(0));
    assert_eq!(data.erd_keyword_to_int("Single", 1, "First"), Some(1));
    let config = Config { use_erd: false, ..config };
    data.load_erd_data(&csv, &erb, vars, &config, &mut diag).unwrap();
    assert!(!data.is_any_erd_identifier("First"));
    fs::remove_dir_all(dir).unwrap();
}

#[test]
fn read_only_emuera_net_reference_csv_and_erd() {
    let dir = Path::new(r"E:\AI_temp\Emuera.NET 1824+v24+EMv18+EEv56+Rikaichan");
    let csv = dir.join("CSV");
    let erb = dir.join("ERB");
    if !csv.join("GameBase.csv").is_file() || !erb.join("COLUMNDIV@2.ERD").is_file() {
        return;
    }

    let config = Config { use_erd: true, ic_variable: true, ..Config::default() };
    let mut diag = DiagnosticSink::new(1, false);
    let game = GameBase::load_from_csv(&csv.join("GameBase.csv"), &config, &mut diag).unwrap();
    assert!(game.version_name.is_empty());
    assert!(game.url.is_empty());
    let mut data = ConstantData::load_data(&csv, &config, &mut diag).unwrap();
    assert_eq!(data.csv_name_list(CsvNameTable::Palam)[0].as_deref(), Some("能力0"));
    let vars: &[(&str, &[usize], bool)] = &[
        ("HOGE", &[3], false),
        ("BOGE", &[3], false),
        ("HOGES", &[3], false),
        ("CHOGE", &[3], false),
        ("HOGE2D", &[3, 3], false),
        ("HOGE3D", &[3, 3, 3], false),
        ("COLUMNDIV", &[10, 100], true),
    ];
    data.load_erd_data(&csv, &erb, vars, &config, &mut diag).unwrap();
    assert_eq!(data.erd_int_to_name("HOGE", 1, 0), Some("あああ"));
    assert_eq!(data.erd_int_to_name("BOGE", 1, 0), Some("あああ"));
    assert_eq!(data.erd_int_to_name("HOGES", 1, 0), Some("かかか"));
    assert_eq!(data.erd_int_to_name("CHOGE", 1, 0), Some("AAA"));
    assert_eq!(data.erd_int_to_name("HOGE2D", 2, 0), Some("かかか"));
    assert_eq!(data.erd_int_to_name("HOGE3D", 3, 0), Some("さささ"));
    assert_eq!(data.erd_keyword_to_int("COLUMNDIV", 2, "WIDTH"), Some(1));
}
