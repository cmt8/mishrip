//! D-2396. Compare actual spells, then check whether a free cast happened.
use card_model::{Keyword, describe::rules_text};
use engine_core::{
    ChoiceKind, GameConfig, OptionDesc, PlayerId, Response, layers::chars, player_view,
    testing::Scenario, turn::Step, zones::Zone::*,
};
use harness::{forge_test_blockers, forge_test_catalog, load_json, save_json, script::Script};
const A: PlayerId = PlayerId(0);
const B: PlayerId = PlayerId(1);
const WATCH:&str="Name:Test Hill Beacon
ManaCost:0
Types:Artifact
T:Mode$ SpellCast | ValidCard$ Instant,Sorcery | ValidActivatingPlayer$ You | ActivatorThisTurnCast$ EQ1 | Execute$ Offer | TriggerZones$ Battlefield | TriggerDescription$ Text.
SVar:Offer:DB$ Play | Valid$ Card.nonLand+YouOwn+sharesCardTypeWith TriggeredCard | ValidSA$ Spell.cmcLTPrice | ValidZone$ Hand | WithoutManaCost$ True | Optional$ True | RememberPlayed$ True | SubAbility$ Hatch
SVar:Hatch:DB$ Token | TokenScript$ test_hill_gull | TokenOwner$ You | ConditionDefined$ Remembered | ConditionPresent$ Card | ConditionCompare$ EQ0 | PumpKeywords$ Haste | PumpDuration$ EOT | SubAbility$ Clear
SVar:Clear:DB$ Cleanup | ClearRemembered$ True
SVar:Price:TriggeredCard$CardManaCost
Oracle:Text.";
const GULL: (&str, &str) = (
    "test_hill_gull",
    "Name:Test Hill Gull\nManaCost:no cost\nTypes:Creature Bird\nPT:1/1\nOracle:",
);
const DOUBLE: &str = "Name:Test Hill Twin\nManaCost:1 G\nTypes:Enchantment\nR:Event$ CreateToken | ActiveZones$ Battlefield | ValidToken$ Card.YouCtrl | ReplaceWith$ Twice | Description$ Text.\nSVar:Twice:DB$ ReplaceToken | Type$ Amount\nOracle:Text.";
const BIG: &str = "Name:Test Hill Echo\nManaCost:X\nTypes:Instant\nA:SP$ GainLife | LifeAmount$ X | SpellDescription$ Text.\nSVar:X:Count$xPaid\nOracle:Text.";
const STOP: &str = "Name:Test Hill Silence\nManaCost:0\nTypes:Instant\nA:SP$ Counter | TargetType$ Spell | ValidTgts$ Card | SpellDescription$ Text.\nOracle:Text.";
const SMALL: &str = "Name:Test Hill Pebble\nManaCost:2\nTypes:Instant\nA:SP$ GainLife | LifeAmount$ 5 | SpellDescription$ Text.\nOracle:Text.";
const SLOW: &str = "Name:Test Hill Rise\nManaCost:0\nTypes:Sorcery\nA:SP$ GainLife | LifeAmount$ 4 | SpellDescription$ Text.\nOracle:Text.";
const BOTH: &str = "Name:Test Hill Mouse\nManaCost:1\nTypes:Creature Mouse\nPT:1/1\nAlternateMode:Modal\nOracle:\n\nALTERNATE\n\nName:Test Hill Spark\nManaCost:U\nTypes:Instant\nA:SP$ GainLife | LifeAmount$ 7 | SpellDescription$ Text.\nOracle:Text.";
const BIRD: &str = "Name:Test Hill Song\nManaCost:2\nTypes:Kindred Sorcery Bird\nA:SP$ GainLife | LifeAmount$ 2 | SpellDescription$ Text.\nOracle:Text.";
const FISH: &str = "Name:Test Hill Pool\nManaCost:1\nTypes:Kindred Enchantment Fish\nOracle:";
fn scene(hand: &[&str]) -> Scenario {
    let mut sc = Scenario::new(
        GameConfig::constructed_1v1(),
        forge_test_catalog(
            &[WATCH, DOUBLE, BIG, STOP, SMALL, SLOW, BOTH, BIRD, FISH],
            &[GULL],
        ),
        2396,
    );
    for p in [A, B] {
        sc.library(p, "Forest", 8);
    }
    sc.turn(A, Step::PrecombatMain);
    sc.cards(A, Battlefield, &["Forest", "Forest", "Forest"]);
    sc.cards(A, Hand, hand);
    sc
}
#[test]
fn compare_mana_value_with_x_and_filter_each_proposed_face_even_after_a_counter() {
    for counter in [false, true] {
        let mut sc = scene(&[
            "Test Hill Echo",
            "Test Hill Pebble",
            "Test Hill Rise",
            "Test Hill Mouse",
        ]);
        let beacon = sc.card(A, Battlefield, "Test Hill Beacon");
        sc.card(B, Hand, "Test Hill Silence");
        let mut s = Script::new(sc.build());
        let text = rules_text(s.st.card_def(beacon)).join(" ");
        assert!(
            text.contains("lesser mana value")
                && text.contains("shares a card type")
                && text.contains("haste until end of turn"),
            "{text}"
        );
        s.cast("Test Hill Echo").x(2).pay();
        assert_eq!(s.st.stack.len(), 2);
        if counter {
            let spell = s.st.stack[0].id;
            s.pass()
                .cast("Test Hill Silence")
                .target_object(spell)
                .pass_all();
            assert!(s.find(A, Graveyard, "Test Hill Echo").is_some());
        }
        s.pass_all();
        assert!(matches!(s.kind(), ChoiceKind::PlayNow { free: true, .. }));
        let card = s.find(A, Hand, "Test Hill Mouse").unwrap();
        assert_eq!(s.options(), &[OptionDesc::CastFace { card, face: 1 }]);
        assert!(player_view(&s.st, B).revealed.is_empty());
        let mut g = Script::new(load_json(&save_json(&s.st)).unwrap());
        for t in [&mut s, &mut g] {
            t.respond(Response::Pick(vec![0])).pay();
            assert_eq!(t.st.stack.len(), if counter { 1 } else { 2 });
            assert!(t.find(A, Battlefield, "Test Hill Gull").is_none());
            t.pass_all();
            assert_eq!(t.st.player(A).life, 27);
        }
        assert_eq!(s.st.state_hash(), g.st.state_hash());
    }
}
#[test]
fn kindred_is_a_shared_card_type_and_a_sorcery_can_be_cast_now() {
    for name in ["Test Hill Pool", "Test Hill Rise"] {
        let mut sc = scene(&[
            "Test Hill Song",
            "Test Hill Rise",
            "Test Hill Pool",
            "Test Hill Mouse",
        ]);
        sc.card(A, Battlefield, "Test Hill Beacon");
        let mut s = Script::new(sc.build());
        s.cast("Test Hill Song").pay().pass_all();
        assert_eq!(s.options().len(), 2);
        s.pick(
            "shared type",
            |s, o| matches!(o,OptionDesc::Card{card} if s.name(*card)==name),
        )
        .pay();
        assert_eq!(s.st.stack.len(), 2);
        s.pass_all().pass_all();
        assert!(s.find(A, Battlefield, "Test Hill Gull").is_none());
        assert!(s.find(A, Hand, name).is_none());
    }
}
#[test]
fn decline_or_no_legal_spell_gives_each_replacement_token_temporary_haste() {
    for x in [0, 1, 3] {
        let mut sc = scene(&["Test Hill Echo", "Test Hill Pebble"]);
        sc.cards(A, Battlefield, &["Test Hill Beacon", "Test Hill Twin"]);
        let mut s = Script::new(sc.build());
        s.cast("Test Hill Echo").x(x).pay().pass_all();
        if x > 0 {
            assert!(matches!(s.kind(), ChoiceKind::PlayNow { free: true, .. }));
            assert_eq!(s.options().len(), usize::from(x == 3));
            s.respond(Response::Pick(vec![]));
        }
        let gulls: Vec<_> =
            s.st.zones
                .battlefield
                .iter()
                .copied()
                .filter(|&id| s.name(id) == "Test Hill Gull")
                .collect();
        assert_eq!(gulls.len(), 2);
        assert!(gulls.iter().all(|&id| chars(&s.st, id).has(Keyword::Haste)));
        for _ in 0..50 {
            if s.st.turn.active == B {
                break;
            }
            if s.kind() == ChoiceKind::DeclareAttackers {
                s.respond(Response::Pick(vec![]));
            } else {
                s.pass();
            }
        }
        assert_eq!(s.st.turn.active, B);
        assert!(
            gulls
                .iter()
                .all(|&id| !chars(&s.st, id).has(Keyword::Haste))
        );
    }
}
#[test]
fn an_earlier_sorcery_before_the_source_entered_counts_for_the_first_instant_too() {
    let mut s =
        Script::new(scene(&["Test Hill Rise", "Test Hill Beacon", "Test Hill Pebble"]).build());
    s.cast("Test Hill Rise")
        .pass_all()
        .cast("Test Hill Beacon")
        .pass_all()
        .cast("Test Hill Pebble")
        .pay();
    assert_eq!(s.st.stack.len(), 1);
    s.pass_all();
    assert!(s.find(A, Battlefield, "Test Hill Gull").is_none());
}
#[test]
fn variants_need_the_same_comparison_and_exact_success_test() {
    assert_eq!(forge_test_blockers(WATCH), ["token:test_hill_gull"]);
    let tokens = [(GULL.0.to_owned(), GULL.1.to_owned())];
    for bad in [
        WATCH.replace("Spell.cmcLTPrice", "Spell.cmcLEPrice"),
        WATCH.replace("sharesCardTypeWith", "sharesColorWith"),
        WATCH.replace("EQ0", "GT0"),
        WATCH.replace("PumpDuration$ EOT", "PumpDuration$ Permanent"),
        WATCH.replace("TokenOwner$ You", "TokenOwner$ Opponent"),
        WATCH.replace("TriggeredCard$CardManaCost", "Count$xPaid"),
    ] {
        let lib = card_db::forge::Library::build(&[("test".into(), bad.clone())], &tokens, None);
        assert_eq!(lib.unreadable, 0);
        assert!(!lib.blocked.is_empty(), "{bad}");
    }
}
