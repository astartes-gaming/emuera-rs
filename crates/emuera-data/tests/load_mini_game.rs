use emuera_core::{
    Config, DiagnosticSink, RenameMap, ReplaceConfig, UseLanguage, encode_era_str,
};
use emuera_data::{
    CharacterData, ConstantData, CsvNameTable, GameBase, UserDefScope, UserDefinedVarDef,
    VariableCode, VariableData,
};
use std::path::PathBuf;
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
