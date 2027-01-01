//! D-1589. CR 702.16n, 704.5m. The Aura exempts only itself.
use card_model::{Color, Keyword, Quality, describe::rules_text};
use engine_core::{
    GameConfig, OptionDesc, PlayerId, layers::chars, testing::Scenario, turn::Step, zones::Zone::*,
};
use harness::{forge_test_blockers, forge_test_catalog, load_json, save_json, script::Script};
const A: PlayerId = PlayerId(0);
const B: PlayerId = PlayerId(1);
const HOST: &str = "Test Copper Frog";
const NAME: &str = "Test Pocket Veil";
const VEIL: &str = "Name:Test Pocket Veil\nManaCost:W\nTypes:Enchantment Aura\nK:Enchant:Creature\n\
 K:ETBReplacement:Other:Pick\n\
 SVar:Pick:DB$ ChooseColor | Defined$ You | SpellDescription$ As CARDNAME enters, choose a color.\n\
 S:Mode$ Continuous | AffectedDefined$ Enchanted | Affected$ Creature | AddKeyword$ Protection:Card.ChosenColor:chosenColor:Card.CardUID_HostCardUID | Description$ Text.\n\
 A:AB$ ChangeZone | Cost$ W | Origin$ Battlefield | Destination$ Hand | SpellDescription$ Text.\nOracle:Enchanted creature has protection from the chosen color.";
const FROG: &str = "Name:Test Copper Frog\nManaCost:1\nTypes:Creature Frog\nPT:2/2\nOracle:";
const OLD: &str = "Name:Test Ribbon\nManaCost:W\nTypes:Enchantment Aura\nK:Enchant:Creature\nS:Mode$ Continuous | AffectedDefined$ Enchanted | AddPower$ 1 | Description$ Text.\nOracle:Text.";
const ECHO: &str = "Name:Test Echo\nManaCost:0\nTypes:Instant\nA:SP$ Pump | ValidTgts$ Creature | KW$ Protection from white | SpellDescription$ Text.\nOracle:Text.";
const TOOL: &str =
    "Name:Test Buckle\nManaCost:W\nTypes:Artifact Equipment\nK:Equip:1\nOracle:Text.";

fn scene(veil: &str) -> Scenario {
    let mut sc = Scenario::new(
        GameConfig::commander(2),
        forge_test_catalog(&[veil, FROG, OLD, ECHO, TOOL], &[]),
        1589,
    );
    sc.turn(A, Step::PrecombatMain);
    for p in [A, B] {
        sc.library(p, "Forest", 8);
    }
    sc.cards(A, Battlefield, &["Plains", "Plains"]);
    sc.cards(A, Hand, &[NAME, "Test Ribbon", "Test Echo"]);
    sc
}
fn fixed(quality: &str) -> String {
    VEIL.lines()
        .filter(|s| !s.starts_with("SVar:Pick") && !s.starts_with("K:ETBReplacement"))
        .collect::<Vec<_>>()
        .join("\n")
        .replace("Card.ChosenColor:chosenColor", quality)
        .replace(
            "Enchanted creature has protection from the chosen color.",
            "Text.",
        )
}
#[test]
fn choosing_its_own_color_protects_the_host_but_only_keeps_this_aura_attached() {
    let mut sc = scene(VEIL);
    let host = sc.card(A, Battlefield, HOST);
    let older = sc.card(B, Battlefield, "Test Ribbon");
    let tool = sc.card(A, Battlefield, "Test Buckle");
    sc.attach(older, host);
    sc.attach(tool, host);
    let mut s = Script::new(sc.build());
    let text = rules_text(s.st.card_def(s.find(A, Hand, NAME).unwrap())).join(" ");
    assert!(
        text.contains("protection from the chosen color")
            && text.contains("doesn't remove this Aura"),
        "{text}"
    );
    s.cast(NAME).target_object(host).pay().pass_all();
    let mut saved = Script::new(load_json(&save_json(&s.st)).unwrap());
    for g in [&mut s, &mut saved] {
        g.pick("white", |_, o| {
            *o == OptionDesc::Color {
                color: Color::White,
            }
        });
        let aura = g.find(A, Battlefield, NAME).unwrap();
        assert_eq!(g.st.object(aura).attached_to, Some(host));
        assert_eq!(g.st.object(tool).attached_to, None);
        assert!(g.find(B, Graveyard, "Test Ribbon").is_some());
        assert!(chars(&g.st, host).has(Keyword::Protection(Quality::Color(Color::White))));
        assert!(!g.can_cast("Test Ribbon"));
        g.activate(NAME).pay().pass_all();
        assert!(g.find(A, Hand, NAME).is_some());
        assert!(!chars(&g.st, host).has(Keyword::Protection(Quality::Color(Color::White))));
        g.st.check_invariants().unwrap();
    }
    assert_eq!(s.st.state_hash(), saved.st.state_hash());
}
#[test]
fn an_independent_instance_of_the_same_protection_removes_the_exempt_aura() {
    let mut sc = scene(&fixed("Card.White:white"));
    let host = sc.card(A, Battlefield, HOST);
    let mut s = Script::new(sc.build());
    s.cast(NAME).target_object(host).pay().pass_all();
    assert!(s.find(A, Battlefield, NAME).is_some());
    s.cast("Test Echo").target_object(host).pass_all();
    assert!(s.find(A, Graveyard, NAME).is_some());
    assert!(chars(&s.st, host).has(Keyword::Protection(Quality::Color(Color::White))));
}
#[test]
fn protection_from_enchantments_also_respects_the_single_exception() {
    let mut sc = scene(&fixed("Enchantment:enchantments"));
    let host = sc.card(B, Battlefield, HOST);
    let other = sc.card(A, Battlefield, "Test Ribbon");
    sc.attach(other, host);
    let mut s = Script::new(sc.build());
    s.cast(NAME).target_object(host).pay().pass_all();
    assert!(s.find(A, Battlefield, NAME).is_some());
    assert!(s.find(A, Graveyard, "Test Ribbon").is_some());
    assert!(!s.can_cast("Test Ribbon"));
}
#[test]
fn unbound_qualities_other_exceptions_and_non_aura_grants_remain_blocked() {
    for bad in [
        fixed("Card.ChosenColor:chosenColor")
            .replace("Oracle:Text.", "Oracle:Protection from the chosen color."),
        VEIL.replace("Card.CardUID_HostCardUID", "Aura"),
        VEIL.replace("Card.CardUID_HostCardUID", "Card.CardUID_HostCardUID:Extra"),
        VEIL.replace("AffectedDefined$ Enchanted | ", ""),
        VEIL.replace("Enchantment Aura\nK:Enchant:Creature", "Enchantment"),
    ] {
        assert!(!forge_test_blockers(&bad).is_empty(), "{bad}");
    }
}

fn all_colors() -> String {
    fixed("Card.nonColorless:each color")
        .replace(":Card.CardUID_HostCardUID", ":Aura")
        .replace("AddKeyword$", "AddPower$ 2 | AddToughness$ 2 | AddKeyword$")
}

fn controlled_colors() -> String {
    fixed("Card.ColorsYouCtrl:colorsYouCtrl").replace("Affected$ Creature | ", "")
}

#[test]
fn sparing_all_auras_keeps_an_opponents_aura_but_does_not_legalize_new_ones() {
    let mut sc = scene(&all_colors());
    let host = sc.card(A, Battlefield, HOST);
    let older = sc.card(B, Battlefield, "Test Ribbon");
    let tool = sc.card(A, Battlefield, "Test Buckle");
    sc.attach(older, host);
    sc.attach(tool, host);
    let mut g = Script::new(sc.build());
    g.cast(NAME).target_object(host).pay().pass_all();
    let saved = Script::new(load_json(&save_json(&g.st)).unwrap());
    for game in [&g, &saved] {
        let aura = game.find(A, Battlefield, NAME).unwrap();
        let c = chars(&game.st, host);
        assert_eq!((c.power, c.toughness), (Some(5), Some(4)));
        for color in Color::ALL {
            assert!(c.has(Keyword::Protection(Quality::Color(color))));
        }
        for id in [aura, older] {
            assert_eq!(game.st.object(id).attached_to, Some(host));
            assert!(engine_core::attach::may_attach(&game.st, id, host));
        }
        assert_eq!(game.st.object(tool).attached_to, None);
        assert!(!game.can_cast("Test Ribbon"));
        assert!(!engine_core::protection::may_attach(
            &game.st,
            &chars(&game.st, older),
            host
        ));
        game.st.check_invariants().unwrap();
    }
    // A separate instance has no exception. The source is colorless.
    g.cast("Test Echo").target_object(host).pass_all();
    assert!(g.find(A, Graveyard, NAME).is_some());
    assert!(g.find(B, Graveyard, "Test Ribbon").is_some());
    assert_eq!(chars(&g.st, host).power, Some(2));
}

#[test]
fn the_auras_controller_supplies_the_colors_and_only_this_aura_is_exempt() {
    const GEM: &str = "Name:Test Ruby\nManaCost:R\nTypes:Artifact\nA:AB$ ChangeZone | Cost$ 0 | Origin$ Battlefield | Destination$ Hand | SpellDescription$ Text.\nOracle:Text.";
    const PEARL: &str = "Name:Test Pearl\nManaCost:U\nTypes:Artifact\nOracle:Text.";
    let mut sc = Scenario::new(
        GameConfig::free_for_all(2),
        forge_test_catalog(&[&controlled_colors(), FROG, OLD, GEM, PEARL], &[]),
        2570,
    );
    sc.turn(A, Step::PrecombatMain);
    for p in [A, B] {
        sc.library(p, "Forest", 8);
    }
    sc.card(A, Battlefield, "Plains");
    sc.card(A, Battlefield, "Test Ruby");
    sc.card(B, Battlefield, "Test Pearl");
    let host = sc.card(B, Battlefield, HOST);
    let old = sc.card(B, Battlefield, "Test Ribbon");
    sc.attach(old, host);
    sc.card(A, Hand, NAME);
    let mut g = Script::new(sc.build());
    g.cast(NAME).target_object(host).pay().pass_all();
    let aura = g.find(A, Battlefield, NAME).unwrap();
    assert_eq!(g.st.object(aura).attached_to, Some(host));
    assert!(g.find(B, Graveyard, "Test Ribbon").is_some());
    let protected =
        |g: &Script, color| chars(&g.st, host).has(Keyword::Protection(Quality::Color(color)));
    assert!(protected(&g, Color::White) && protected(&g, Color::Red));
    assert!(!protected(&g, Color::Blue));
    g.activate("Test Ruby").pass_all();
    assert!(protected(&g, Color::White));
    assert!(!protected(&g, Color::Red));
    g.st.check_invariants().unwrap();
}

#[test]
fn distinguish_the_two_scopes_of_an_attachment_exception() {
    for valid in [all_colors(), controlled_colors()] {
        assert!(forge_test_blockers(&valid).is_empty());
        for bad in [
            valid.replace("AffectedDefined$ Enchanted", "AffectedDefined$ Self"),
            valid.replace("AddKeyword$", "AddHiddenKeyword$"),
            valid.replace("Enchantment Aura\nK:Enchant:Creature", "Enchantment"),
        ] {
            assert!(!forge_test_blockers(&bad).is_empty(), "{bad}");
        }
    }
    for bad in [
        all_colors().replace("color:Aura", "color:Equipment"),
        all_colors().replace("nonColorless", "White"),
        controlled_colors().replace("Card.CardUID_HostCardUID", "Aura"),
    ] {
        assert!(!forge_test_blockers(&bad).is_empty(), "{bad}");
    }
}
