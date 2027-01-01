//! CR 701.71a. Creation and the loyalty instruction have different recipients.
use card_model::{CardType, CounterKind, describe::rules_text};
use engine_core::{
    ChoiceKind, GameConfig, ObjectId, OptionDesc, PlayerId, Response, layers::chars,
    testing::Scenario, zones::Zone::*,
};
use harness::{forge_test_catalog, load_json, save_json, script::Script};
const A: PlayerId = PlayerId(0);
const B: PlayerId = PlayerId(1);
const KEY: &str = "u_empower_jace";
const NAME: &str = "Test Mist Ring";
const CREATE: &str = "Name:Test Mist Ring\nManaCost:0\nTypes:Sorcery\nA:SP$ Empower | Type$ Jace | Num$ 3 | SpellDescription$ Text.\nOracle:Text.";
const JACE: &str = "Name:Test Fog Walker\nManaCost:no cost\nColors:blue\nTypes:Planeswalker Jace\nLoyalty:0\nA:AB$ Draw | Cost$ SubCounter<3/LOYALTY> | Planeswalker$ True | Defined$ You | NumCards$ 1 | SpellDescription$ Text.\nOracle:Text.";
const OTHER: &str = "Name:Test Rain Walker\nManaCost:2\nTypes:Planeswalker Jace\nLoyalty:2\nA:AB$ GainLife | Cost$ SubCounter<1/LOYALTY> | Planeswalker$ True | LifeAmount$ 1 | SpellDescription$ Text.\nOracle:Text.";
const KEEP: &str = "Name:Test Lamp Guard\nManaCost:2\nTypes:Creature Fox\nPT:2/2\nS:Mode$ IgnorePlaneswalkerZeroLoyaltyRule | ValidCard$ Planeswalker.YouCtrl | Description$ Text.\nS:Mode$ Continuous | Affected$ Planeswalker.YouCtrl | AddAbility$ Heal | Description$ Text.\nSVar:Heal:AB$ GainLife | Cost$ AddCounter<2/LOYALTY> | Planeswalker$ True | LifeAmount$ 1 | SpellDescription$ Text.\nOracle:Text.";
const REMOVE: &str = "Name:Test Lamp Snuff\nManaCost:0\nTypes:Instant\nA:SP$ Destroy | ValidTgts$ Permanent | SpellDescription$ Text.\nOracle:Text.";
const DOUBLE: &str = "Name:Test Fog Mirror\nManaCost:2\nTypes:Enchantment\nR:Event$ CreateToken | ActiveZones$ Battlefield | ValidToken$ Card.YouCtrl | ReplaceWith$ Twin | Description$ Text.\nSVar:Twin:DB$ ReplaceToken | Type$ Amount\nOracle:Text.";
const COUNTERS: &str = "Name:Test Fog Echo\nManaCost:2\nTypes:Enchantment\nR:Event$ AddCounter | ActiveZones$ Battlefield | ValidCard$ Permanent.YouCtrl+inZoneBattlefield | EffectOnly$ True | ReplaceWith$ More | Description$ Text.\nSVar:More:DB$ ReplaceCounter | ChooseCounter$ True | Amount$ X\nSVar:X:ReplaceCount$CounterNum/Twice\nOracle:Text.";
fn scene(n: u32) -> Scenario {
    let mut sc = Scenario::new(
        GameConfig::commander(2),
        forge_test_catalog(
            &[
                &CREATE.replace("Num$ 3", &format!("Num$ {n}")),
                OTHER,
                KEEP,
                REMOVE,
                DOUBLE,
                COUNTERS,
            ],
            &[(KEY, JACE)],
        ),
        2539,
    );
    sc.library(A, "Island", 6);
    sc.library(B, "Island", 6);
    sc.card(A, Hand, NAME);
    sc
}
fn loyalty(s: &Script, id: ObjectId) -> u32 {
    s.st.object(id).counters_of(CounterKind::LOYALTY)
}
fn tokens(s: &Script) -> Vec<ObjectId> {
    s.st.zones
        .battlefield
        .iter()
        .copied()
        .filter(|&id| s.st.object(id).is_token)
        .collect()
}
fn resolve(sc: Scenario) -> Script {
    let mut s = Script::new(sc.build());
    s.cast(NAME).pay().pass_all();
    s
}
fn other(sc: &mut Scenario, p: PlayerId, token: bool) -> ObjectId {
    let id = sc.card(p, Battlefield, "Test Rain Walker");
    sc.st.objects.get_mut(&id).unwrap().is_token = token;
    sc.counters(id, CounterKind::LOYALTY, 2);
    id
}
#[test]
fn nontokens_and_opposing_tokens_do_not_prevent_creation() {
    let mut sc = scene(3);
    sc.card(A, Hand, NAME);
    let mine = other(&mut sc, A, false);
    let theirs = other(&mut sc, B, true);
    let mut s = resolve(sc);
    let token = s.find(A, Battlefield, "Test Fog Walker").unwrap();
    assert!(s.st.object(token).is_token);
    let c = chars(&s.st, token);
    assert!(c.is(CardType::Planeswalker) && c.has_subtype("Jace"));
    assert_eq!(loyalty(&s, token), 3);
    s.cast(NAME).pay().pass_all();
    assert_eq!(loyalty(&s, token), 6);
    assert_eq!((loyalty(&s, mine), loyalty(&s, theirs)), (2, 2));
    assert_eq!(tokens(&s).len(), 2);
    s.activate("Test Fog Walker").pass_all();
    assert_eq!(loyalty(&s, token), 3);
    assert_eq!(s.st.zones.list(Hand, A).len(), 1);
    assert!(!s.has(|_, o| matches!(o,OptionDesc::ActivateAbility{source,..}if *source==token)));
}
#[test]
fn a_controlled_token_copy_qualifies_by_type_even_if_owned_by_an_opponent() {
    let mut sc = scene(2);
    let id = other(&mut sc, B, true);
    sc.st.objects.get_mut(&id).unwrap().controller = A;
    let s = resolve(sc);
    assert_eq!(tokens(&s), [id]);
    assert_eq!(loyalty(&s, id), 4);
}
#[test]
fn a_doubled_creation_chooses_before_sbas_and_then_doubles_only_the_chosen_counters() {
    for i in [0, 1] {
        let mut sc = scene(3);
        sc.cards(A, Battlefield, &["Test Fog Mirror", "Test Fog Echo"]);
        let mut s = resolve(sc);
        assert_eq!(s.kind(), ChoiceKind::EmpowerJace { count: 3 });
        let actors = tokens(&s);
        assert_eq!(actors.len(), 2);
        assert!(actors.iter().all(|&id| loyalty(&s, id) == 0));
        assert_eq!(s.options().len(), 2);
        let OptionDesc::Card { card } = s.options()[i] else {
            panic!("token")
        };
        s.st = load_json(&save_json(&s.st)).unwrap();
        s.respond(Response::Pick(vec![i]));
        assert_eq!(s.kind(), ChoiceKind::Priority);
        assert_eq!(tokens(&s), [card]);
        assert_eq!(loyalty(&s, card), 6);
    }
}
#[test]
fn zero_still_creates_and_only_the_controllers_planeswalkers_are_protected() {
    let mut sc = scene(0);
    sc.card(A, Battlefield, "Test Lamp Guard");
    let other = sc.card(B, Battlefield, "Test Rain Walker");
    sc.card(A, Hand, "Test Lamp Snuff");
    let mut s = resolve(sc);
    assert!(!s.st.objects.contains_key(&other));
    assert!(s.find(B, Graveyard, "Test Rain Walker").is_some());
    let token = s.find(A, Battlefield, "Test Fog Walker").unwrap();
    assert_eq!(loyalty(&s, token), 0);
    s.cast("Test Lamp Snuff")
        .target("Test Lamp Guard")
        .pay()
        .pass_all();
    assert!(tokens(&s).is_empty());
}
#[test]
fn a_granted_plus_ability_is_legal_at_zero_and_consumes_the_same_activation() {
    let mut sc = scene(0);
    sc.card(A, Battlefield, "Test Lamp Guard");
    let mut s = resolve(sc);
    let token = s.find(A, Battlefield, "Test Fog Walker").unwrap();
    assert_eq!(
        s.options()
            .iter()
            .filter(|o| matches!(o,OptionDesc::ActivateAbility{source,..}if *source==token))
            .count(),
        1
    );
    s.activate("Test Fog Walker").pass_all();
    assert_eq!(loyalty(&s, token), 2);
    assert_eq!(s.st.player(A).life, 41);
    assert!(!s.has(|_, o| matches!(o,OptionDesc::ActivateAbility{source,..}if *source==token)));
}
#[test]
fn blocked_wrong_kinds_players_and_token_entry_modifications() {
    use card_db::forge::Library;
    let compile = |card: &str, token: &str| {
        Library::build(
            &[("mist".into(), card.into())],
            &[(KEY.into(), token.into())],
            None,
        )
    };
    let lib = compile(CREATE, JACE);
    assert!(
        rules_text(&lib.cards[NAME].def)
            .join(" ")
            .contains("Empower Jace 3")
    );
    for s in [
        CREATE.replace("Type$ Jace", "Type$ Teferi"),
        CREATE.replace("Num$ 3", "Num$ 3 | Defined$ Opponent"),
        CREATE.replace("Num$ 3", "Num$ 3 | RememberTokens$ True"),
        KEEP.replace("Planeswalker.YouCtrl", "Planeswalker"),
    ] {
        assert!(!compile(&s, JACE).blocked.is_empty(), "{s}");
    }
    assert!(
        !compile(CREATE, &JACE.replace("Loyalty:0", "Loyalty:1"))
            .blocked_tokens
            .is_empty()
    );
}

const MOMENT: &str = "Name:Test Mist Moment\nManaCost:0\nTypes:Instant\nA:SP$ Effect | StaticAbilities$ Time | SubAbility$ Mist | SpellDescription$ Text.\nSVar:Time:Mode$ CastWithFlash | ValidCard$ Planeswalker.Jace+YouCtrl | ValidSA$ Activated.Loyalty | Caster$ You | Description$ Text.\nSVar:Mist:DB$ Empower | Type$ Jace | Num$ 6 | SpellDescription$ Text.\nOracle:Text.";
fn offered(s: &Script, id: ObjectId) -> bool {
    s.has(|_, o| matches!(o,OptionDesc::ActivateAbility{source,..}if *source==id))
}
#[test]
fn subtype_loyalty_timing_applies_to_new_tokens_during_an_opponents_turn_but_ends_at_cleanup() {
    use engine_core::turn::Step;
    let nonmatching = OTHER
        .replace("Test Rain Walker", "Test Ice Walker")
        .replace("Planeswalker Jace", "Planeswalker Ajani");
    let mut sc = Scenario::new(
        GameConfig::commander(2),
        forge_test_catalog(&[MOMENT, OTHER, &nonmatching, REMOVE], &[(KEY, JACE)]),
        2540,
    );
    sc.turn(B, Step::Upkeep);
    sc.library(A, "Island", 7);
    sc.library(B, "Island", 7);
    sc.card(A, Hand, "Test Mist Moment");
    sc.card(B, Hand, "Test Lamp Snuff");
    let prior = other(&mut sc, A, false);
    let theirs = other(&mut sc, B, false);
    let ajani = sc.card(A, Battlefield, "Test Ice Walker");
    sc.counters(ajani, CounterKind::LOYALTY, 2);
    let mut s = Script::new(sc.build());
    assert_eq!(s.who(), B);
    s.pass();
    assert!(!offered(&s, prior));
    s.cast("Test Mist Moment").pay().pass_all();
    assert_eq!(s.who(), B);
    assert!(!offered(&s, theirs));
    let token = s.find(A, Battlefield, "Test Fog Walker").unwrap();
    assert_eq!(loyalty(&s, token), 6);
    s.cast("Test Lamp Snuff").target_object(ajani).pay().pass();
    assert!(offered(&s, prior));
    assert!(offered(&s, token));
    assert!(!offered(&s, ajani));
    assert!(!offered(&s, theirs));
    let mut restored = Script::new(load_json(&save_json(&s.st)).unwrap());
    for g in [&mut s, &mut restored] {
        g.activate("Test Fog Walker");
        assert_eq!(g.st.stack.len(), 2);
        assert_eq!(loyalty(g, token), 3);
        g.pass_all().pass();
        assert!(offered(g, prior));
        assert!(!offered(g, token));
        g.pass_all();
        for _ in 0..26 {
            if g.st.turn.active == A && g.st.turn.step == Step::Upkeep {
                break;
            }
            g.pass();
        }
        assert_eq!((g.who(), g.st.turn.step), (A, Step::Upkeep));
        assert!(!offered(g, prior));
        assert!(!offered(g, token));
    }
    assert_eq!(s.st.state_hash(), restored.st.state_hash());
}
#[test]
fn timing_rejects_unknown_selectors_or_player_and_duration_changes() {
    for (a, b) in [
        ("Jace+YouCtrl", "Jace+OppCtrl"),
        ("Jace+YouCtrl", "Other+YouCtrl"),
        ("Caster$ You", "Caster$ Opponent"),
        ("Activated.Loyalty", "Activated"),
        (
            "StaticAbilities$ Time",
            "StaticAbilities$ Time | Duration$ UntilYourNextTurn",
        ),
    ] {
        let bad = MOMENT.replace(a, b);
        let lib = card_db::forge::Library::build(
            &[("moment".into(), bad)],
            &[(KEY.into(), JACE.into())],
            None,
        );
        assert!(!lib.blocked.is_empty(), "{b}");
    }
}
