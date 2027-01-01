//! D-1121. One exiled card supplies the copiable values. Only
//! the newly created group is excluded from the token sweep.
use card_model::{Keyword, describe::rules_text};
use engine_core::{
    GameConfig, ObjectId, OptionDesc, PlayerId, layers::chars, stack::Target, testing::Scenario,
    turn::Step, zones::Zone::*,
};
use harness::{forge_test_blockers, forge_test_catalog, load_json, save_json, script::Script};
const A: PlayerId = PlayerId(0);
const B: PlayerId = PlayerId(1);
const NAME: &str = "Test Wolf Caller";
const CALLER: &str = "Name:Test Wolf Caller\nManaCost:2 G\nTypes:Creature Wolf Shaman\nPT:1/3\n\
 A:AB$ ChangeZone | Cost$ T | Origin$ Graveyard | Destination$ Exile | ValidTgts$ Creature.ThisTurnEntered | RememberChanged$ True | SubAbility$ Echo | SpellDescription$ Text.\n\
 SVar:Echo:DB$ CopyPermanent | Defined$ Remembered | Controller$ You | AddTypes$ Wolf | RememberTokens$ True | SubAbility$ Sweep\n\
 SVar:Sweep:DB$ ChangeZoneAll | ChangeType$ Wolf.token+!IsRemembered+YouCtrl | Origin$ Battlefield | Destination$ Exile | SubAbility$ Done\n\
 SVar:Done:DB$ Cleanup | ClearRemembered$ True\nOracle:Text.";
const BAT: &str =
    "Name:Test Quiet Bat\nManaCost:1 B\nTypes:Creature Bat\nPT:2/1\nK:Flying\nOracle:Flying";
const TWIN: &str = "Name:Test Wolf Twins\nManaCost:3\nTypes:Enchantment\nR:Event$ CreateToken | ActiveZones$ Battlefield | ValidToken$ Card.YouCtrl | ReplaceWith$ Extra | Description$ Text.\nSVar:Extra:DB$ ReplaceToken | Type$ Amount\nOracle:Text.";
const PACK: &str = "Name:Test Wolf Pack\nManaCost:0\nTypes:Instant\nA:SP$ Token | TokenAmount$ 1 | TokenScript$ test_prior,test_moth | TokenOwner$ You | SpellDescription$ Text.\nOracle:Text.";
const TOKENS: [(&str, &str); 2] = [
    (
        "test_prior",
        "Name:Test Prior Wolf\nManaCost:no cost\nTypes:Creature Wolf\nPT:1/1\nOracle:",
    ),
    (
        "test_moth",
        "Name:Test Prior Moth\nManaCost:no cost\nTypes:Creature Insect\nPT:1/1\nOracle:",
    ),
];
const DROP: &str = "Name:Test Quiet Drop\nManaCost:0\nTypes:Instant\nA:SP$ Destroy | ValidTgts$ Creature | SpellDescription$ Text.\nOracle:Text.";
const EMPTY: &str = "Name:Test Quiet Air\nManaCost:0\nTypes:Instant\nA:SP$ ChangeZone | Origin$ Graveyard | Destination$ Hand | ValidTgts$ Card | SpellDescription$ Text.\nOracle:Text.";
const COPY: &str = "Name:Test Wolf Mirror\nManaCost:0\nTypes:Instant\nA:SP$ CopyPermanent | ValidTgts$ Creature | SpellDescription$ Text.\nOracle:Text.";
fn game(twin: bool) -> (Script, ObjectId, ObjectId) {
    let mut sc = Scenario::new(
        GameConfig::commander(2),
        forge_test_catalog(&[CALLER, BAT, TWIN, PACK, DROP, EMPTY, COPY], &TOKENS),
        1121,
    );
    sc.turn(A, Step::PrecombatMain);
    for p in [A, B] {
        sc.library(p, "Forest", 5);
        sc.card(p, Hand, "Test Wolf Pack");
    }
    if twin {
        sc.card(A, Battlefield, "Test Wolf Twins");
    }
    let caller = sc.card(A, Battlefield, NAME);
    let bat = sc.card(B, Battlefield, "Test Quiet Bat");
    sc.counters(bat, card_model::CounterKind::PlusOne, 3);
    sc.card(A, Graveyard, "Test Quiet Bat");
    sc.cards(
        A,
        Hand,
        &["Test Quiet Drop", "Test Quiet Air", "Test Wolf Mirror"],
    );
    let mut s = Script::new(sc.build());
    let text = rules_text(s.st.card_def(caller)).join(" ");
    assert!(
        text.contains("all other Wolf tokens you control")
            && text.contains("from a graveyard that was put there this turn"),
        "{text}"
    );
    s.cast("Test Wolf Pack")
        .pass_all()
        .pass()
        .cast("Test Wolf Pack")
        .pass_all();
    assert!(!s.has(|_, o| matches!(o,OptionDesc::ActivateAbility{source,..} if *source==caller)));
    s.cast("Test Quiet Drop").target_object(bat).pass_all();
    let card = s.find(B, Graveyard, "Test Quiet Bat").unwrap();
    s.activate(NAME);
    assert_eq!(
        s.options(),
        [OptionDesc::Target {
            target: Target::Object(card)
        }]
    );
    s.target_object(card);
    (s, caller, card)
}
fn tokens(s: &Script, owner: PlayerId, name: &str) -> Vec<ObjectId> {
    s.st.zones
        .battlefield
        .iter()
        .copied()
        .filter(|&id| {
            let o = s.st.object(id);
            o.is_token && o.owner == owner && chars(&s.st, id).name == name
        })
        .collect()
}
#[test]
fn only_other_matching_tokens_you_control_are_exiled() {
    for twin in [false, true] {
        let (mut s, caller, _) = game(twin);
        let n = if twin { 2 } else { 1 };
        assert_eq!(tokens(&s, A, "Test Prior Wolf").len(), n);
        let mut saved = Script::new(load_json(&save_json(&s.st)).unwrap());
        for g in [&mut s, &mut saved] {
            g.pass_all();
            assert!(g.find(B, Exile, "Test Quiet Bat").is_some());
            assert!(g.st.objects.contains_key(&caller));
            assert!(tokens(g, A, "Test Prior Wolf").is_empty());
            assert_eq!(tokens(g, B, "Test Prior Wolf").len(), 1);
            assert_eq!(tokens(g, A, "Test Prior Moth").len(), n);
            let copies = tokens(g, A, "Test Quiet Bat");
            assert_eq!(copies.len(), n);
            g.cast("Test Wolf Mirror")
                .target_object(copies[0])
                .pass_all();
            let more = tokens(g, A, "Test Quiet Bat");
            assert_eq!(more.len(), 2 * n);
            for id in more {
                let c = chars(&g.st, id);
                assert!(c.has_subtype("Bat") && c.has_subtype("Wolf") && c.has(Keyword::Flying));
                assert_eq!(c.power, Some(2));
            }
        }
        assert_eq!(s.st.state_hash(), saved.st.state_hash());
    }
}
#[test]
fn a_missing_target_stops_the_sweep() {
    let (mut s, _, card) = game(false);
    s.cast("Test Quiet Air")
        .target_object(card)
        .pass_all()
        .pass_all();
    assert_eq!(tokens(&s, A, "Test Prior Wolf").len(), 1);
    assert!(tokens(&s, A, "Test Quiet Bat").is_empty());
    assert!(s.find(B, Hand, "Test Quiet Bat").is_some());
}
#[test]
fn mixed_memory_must_be_local_and_only_query_the_token_group() {
    assert!(forge_test_blockers(CALLER).is_empty());
    for bad in [
        CALLER.replace("!IsRemembered", "IsRemembered"),
        CALLER.replace("Wolf.token+", "Wolf."),
        CALLER.replace("ClearRemembered$ True", "ClearImprinted$ True"),
        CALLER.replace(
            "Destination$ Exile | SubAbility$ Done",
            "Destination$ Hand | SubAbility$ Done",
        ),
        CALLER.replace("RememberChanged$ True", "RememberLKI$ True"),
    ] {
        assert!(!forge_test_blockers(&bad).is_empty(), "{bad}");
    }
}
