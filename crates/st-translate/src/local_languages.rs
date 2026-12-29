//! Resolve UI and ASR language keys to the codes used by local tokenizers.
const TAGS: &str = "af:afr_Latn am:amh_Ethi ar:arb_Arab az:azj_Latn be:bel_Cyrl bg:bul_Cyrl bn:ben_Beng bs:bos_Latn ca:cat_Latn cs:ces_Latn cy:cym_Latn da:dan_Latn de:deu_Latn el:ell_Grek en:eng_Latn es:spa_Latn et:est_Latn eu:eus_Latn fa:pes_Arab fi:fin_Latn fr:fra_Latn ga:gle_Latn gl:glg_Latn gu:guj_Gujr he:heb_Hebr hi:hin_Deva hr:hrv_Latn hu:hun_Latn hy:hye_Armn id:ind_Latn is:isl_Latn it:ita_Latn ja:jpn_Jpan jv:jav_Latn ka:kat_Geor kk:kaz_Cyrl km:khm_Khmr kn:kan_Knda ko:kor_Hang lo:lao_Laoo lt:lit_Latn lv:lvs_Latn mk:mkd_Cyrl ml:mal_Mlym mn:khk_Cyrl mr:mar_Deva ms:zsm_Latn mt:mlt_Latn my:mya_Mymr ne:npi_Deva nl:nld_Latn no:nob_Latn pa:pan_Guru pl:pol_Latn ps:pbt_Arab pt:por_Latn ro:ron_Latn ru:rus_Cyrl si:sin_Sinh sk:slk_Latn sl:slv_Latn so:som_Latn sq:als_Latn sr:srp_Cyrl su:sun_Latn sv:swe_Latn sw:swh_Latn ta:tam_Taml te:tel_Telu th:tha_Thai tl:tgl_Latn tr:tur_Latn uk:ukr_Cyrl ur:urd_Arab uz:uzn_Latn vi:vie_Latn zh:zho_Hans zh-TW:zho_Hant";

fn codes() -> impl Iterator<Item = (&'static str, &'static str)> {
    TAGS.split_ascii_whitespace()
        .filter_map(|x| x.split_once(':'))
}

pub(super) fn code(raw: &str) -> String {
    let tag = raw.trim().to_lowercase().replace('_', "-");
    match tag.as_str() {
        "zh-tw" | "zh-hant" | "zh-hk" | "zho-hant" | "zt" => "zh-TW".into(),
        "cmn" | "zho" => "zh".into(),
        "ara" => "ar".into(),
        "fas" => "fa".into(),
        "msa" => "ms".into(),
        "fil" => "tl".into(),
        "nb" => "no".into(),
        _ => {
            let first = tag.split('-').next().unwrap_or_default();
            codes()
                .find(|(_, tag)| tag.starts_with(first) && first.len() == 3)
                .map_or_else(|| first.into(), |(id, _)| id.into())
        }
    }
}

pub(super) fn source(raw: &str, texts: &[String]) -> Result<String, String> {
    if !raw.is_empty() && raw != "auto" {
        return Ok(code(raw));
    }
    whatlang::detect_lang(&texts.join(" "))
        .map(|l| code(l.code()))
        .ok_or_else(|| "Cannot detect the source language. Choose it explicitly.".into())
}

pub(super) fn nllb(id: &str) -> Result<&'static str, String> {
    codes()
        .find(|(k, _)| *k == id)
        .map(|(_, v)| v)
        .ok_or_else(|| format!("No NLLB language code for {id}. Choose another language."))
}

#[test]
fn scripts_and_regions_are_preserved() {
    assert_eq!(nllb(&code("zh_TW")).unwrap(), "zho_Hant");
    assert_eq!(nllb(&code("ja-JP")).unwrap(), "jpn_Jpan");
    assert_eq!(code("eng"), "en");
    assert_eq!(code("pt-BR"), "pt");
}
