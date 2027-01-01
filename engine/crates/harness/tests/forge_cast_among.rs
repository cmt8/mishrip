//! D-879. One cast from the cards milled in each resolution.
use card_model::describe::rules_text;
use engine_core::{
    GameConfig, ObjectId, OptionDesc, PlayerId, testing::Scenario, turn::Step, zones::Zone::*,
};
use harness::{forge_test_blockers, forge_test_catalog, load_json, save_json, script::Script};

const A: PlayerId = PlayerId(0);
const B: PlayerId = PlayerId(1);
const SOURCE: &str = "Test Coal Seeker";
const RAT: &str = "Test Sea Rat";
const CAT: &str = "Test Sea Cat";
const CACHE: &str = "Test Copper Cache";
const GRANT: &str = "SVar:Offer:DB$ Effect | StaticAbilities$ Permit | RememberObjects$ RememberedCard | ForgetOnMoved$ Graveyard,Exile | SubAbility$ Clear\n\
 SVar:Permit:Mode$ Continuous | AffectedZone$ Graveyard,Exile | MayPlayLimit$ 1 | Affected$ Card.nonLand+IsRemembered | MayPlay$ True | Description$ Text.\n\
 SVar:Clear:DB$ Cleanup | ClearRemembered$ True\nOracle:Text.";
const ASH: &str = "Name:Test Cold Ash\nManaCost:3\nTypes:Enchantment\n\
 R:Event$ Moved | ValidCard$ Card.!token+OppOwn | Destination$ Graveyard | ActiveZones$ Battlefield | ReplaceWith$ Shift | Description$ Text.\n\
 SVar:Shift:DB$ ChangeZone | Defined$ ReplacedCard | Origin$ All | Hidden$ True | Destination$ Exile\nOracle:Text.";
const RODENT: &str = "Name:Test Sea Rat\nManaCost:0\nTypes:Creature Rat\nPT:1/1\nOracle:";
const FELINE: &str =
    "Name:Test Sea Cat\nManaCost:0\nTypes:Creature Cat\nPT:2/2\nK:Flash\nOracle:Flash";
const TOKEN: (&str, &str) = (
    "c_a_test_cache",
    "Name:Test Copper Cache\nManaCost:no cost\nTypes:Artifact\nOracle:Text.",
);

fn script(attack: bool) -> String {
    let action = if attack {
        "S:Mode$ CantBlockBy | ValidAttacker$ Creature.Self | ValidBlocker$ Creature.powerGTX | Description$ Text.\n\
   SVar:X:Count$CardPower\n\
   T:Mode$ Attacks | Execute$ Scatter | ValidCard$ Card.Self | TriggerZones$ Battlefield | TriggerDescription$ Text.\n\
   SVar:Scatter:DB$ Mill | Defined$ Player | NumCards$ 1 | RememberMilled$ True | SubAbility$ Make\n\
   SVar:Make:DB$ Token | ConditionDefined$ Remembered | ConditionPresent$ Land | TokenOwner$ You | TokenScript$ c_a_test_cache | SubAbility$ Offer"
    } else {
        "A:AB$ Mill | Cost$ 0 | Defined$ Player | NumCards$ 1 | RememberMilled$ True | SubAbility$ Offer | SpellDescription$ Text."
    };
    format!("Name:{SOURCE}\nManaCost:2\nTypes:Creature Dog\nPT:3/3\n{action}\n{GRANT}")
}

fn scene(attack: bool, top_a: &str, top_b: &str) -> Scenario {
    let mut sc = Scenario::new(
        GameConfig::constructed_1v1(),
        forge_test_catalog(&[&script(attack), ASH, RODENT, FELINE], &[TOKEN]),
        879,
    );
    for (p, top) in [(A, top_a), (B, top_b)] {
        sc.library(p, "Island", 12);
        sc.cards(p, Library, &[CAT, top]);
    }
    sc.card(A, Battlefield, SOURCE);
    sc.turn(
        A,
        if attack {
            Step::BeginningOfCombat
        } else {
            Step::PrecombatMain
        },
    );
    sc
}
fn options(s: &Script) -> Vec<ObjectId> {
    s.options()
        .iter()
        .filter_map(|o| match o {
            OptionDesc::ZoneCast { card, .. } => Some(*card),
            _ => None,
        })
        .collect()
}
fn cast(s: &mut Script, id: ObjectId) {
    s.pick(
        "among",
        |_, o| matches!(o,OptionDesc::ZoneCast{card,..} if *card==id),
    )
    .pay()
    .pass_all();
}

#[test]
fn an_attack_grants_a_cast_even_without_the_land_bonus() {
    for land in [true, false] {
        let sc = scene(true, if land { "Mountain" } else { RAT }, CAT);
        let mut s = Script::new(sc.build());
        let id = s.find(A, Battlefield, SOURCE).unwrap();
        let text = rules_text(s.st.card_def(id)).join(" ");
        assert!(
            text.contains("if a land card was milled this way")
                && text.contains("cast one spell from among the cards milled this way this turn"),
            "{text}"
        );
        s.pass_all()
            .pick("attack", |_, o| {
                *o == OptionDesc::Attack {
                    attacker: id,
                    defender: B,
                }
            })
            .pass_all();
        assert_eq!(s.find(A, Battlefield, CACHE).is_some(), land);
        let cat = s.find(B, Graveyard, CAT).unwrap();
        assert_eq!(options(&s), vec![cat]);
        let mut s = Script::new(load_json(&save_json(&s.st)).unwrap());
        cast(&mut s, cat);
        assert!(s.find(B, Battlefield, CAT).is_some());
        assert!(options(&s).is_empty());
    }
}
#[test]
fn one_cast_across_public_destinations_and_owners() {
    for exile in [false, true] {
        let mut sc = scene(false, RAT, CAT);
        if exile {
            sc.card(A, Battlefield, "Test Cold Ash");
        }
        sc.card(A, Graveyard, CAT);
        sc.card(B, Exile, RAT);
        let mut s = Script::new(sc.build());
        s.activate(SOURCE).pass_all();
        let rat = s.find(A, Graveyard, RAT).unwrap();
        let cat = s
            .find(B, if exile { Exile } else { Graveyard }, CAT)
            .unwrap();
        assert_eq!(options(&s).len(), 2);
        for id in [rat, cat] {
            assert!(options(&s).contains(&id));
            let mut g = Script::new(load_json(&save_json(&s.st)).unwrap());
            cast(&mut g, id);
            assert!(options(&g).is_empty());
        }
    }
}
#[test]
fn two_grants_from_one_source_have_separate_uses() {
    let sc = scene(false, RAT, RAT);
    let mut s = Script::new(sc.build());
    s.activate(SOURCE).pass_all().activate(SOURCE).pass_all();
    assert_eq!(options(&s).len(), 4);
    let cat = s.find(B, Graveyard, CAT).unwrap();
    cast(&mut s, cat);
    let remaining = options(&s);
    assert_eq!(remaining.len(), 2);
    assert!(remaining.iter().all(|id| s.name(*id) == RAT));
    cast(&mut s, remaining[0]);
    assert!(options(&s).is_empty());
}
#[test]
fn reject_extra_uses_other_zones_and_non_mills() {
    let s = script(false);
    assert!(
        forge_test_blockers(&s).is_empty(),
        "{:?}",
        forge_test_blockers(&s)
    );
    for (old, new) in [
        ("MayPlayLimit$ 1", "MayPlayLimit$ 2"),
        ("Card.nonLand+IsRemembered", "Card.IsRemembered"),
        ("Graveyard,Exile", "Graveyard,Hand"),
        ("ForgetOnMoved$ Graveyard,Exile", "ForgetOnMoved$ Exile"),
        ("DB$ Effect", "DB$ Effect | Duration$ Permanent"),
        ("RememberMilled$ True | ", ""),
        ("AB$ Mill", "AB$ Draw"),
        ("MayPlay$ True", "MayPlay$ True | MayPlayIgnoreType$ True"),
    ] {
        assert!(
            !forge_test_blockers(&s.replace(old, new)).is_empty(),
            "{old} -> {new}"
        );
    }
}
