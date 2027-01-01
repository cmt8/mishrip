//! D-2144. See docs/rules-notes/d2144-damage-mill.md.
use card_model::describe::rules_text;
use engine_core::{
    ChoiceKind, Event, GameConfig, ObjectId, OptionDesc, PlayerId, Response, testing::Scenario,
    turn::Step, zones::Zone::*,
};
use harness::{forge_test_blockers, forge_test_catalog, load_json, save_json, script::Script};
const A: PlayerId = PlayerId(0);
const B: PlayerId = PlayerId(1);
const SOURCE: &str = "Test Nest";
const RAIDER: &str = "Test Scrounger";
const SPELL:&str="Name:Test Nest
ManaCost:1
Types:Artifact
R:Event$ DamageDone | ActiveZones$ Battlefield | ValidSource$ Creature.Goblin+YouCtrl | ValidTarget$ Player | IsCombat$ True | ExecuteMode$ PerTarget | ReplaceWith$ Spill | Description$ Text.
SVar:Spill:DB$ Mill | Defined$ ReplacedTarget | NumCards$ Cards
SVar:Cards:ReplaceCount$DamageAmount
T:Mode$ ChangesZone | ValidCard$ Creature.!token+OppOwn | Origin$ Library | Destination$ Graveyard | Execute$ Remove | TriggerZones$ Battlefield | TriggerDescription$ Text.
SVar:Remove:DB$ ChangeZone | Defined$ TriggeredCardLKICopy | Origin$ Graveyard | Destination$ Exile | SubAbility$ Insects
SVar:Insects:DB$ Token | TokenScript$ test_bee | TokenOwner$ You
Oracle:Text.";
const TOKEN: &str =
    "Name:Test Busy Bee\nManaCost:no cost\nTypes:Creature Insect\nColors:green\nPT:1/1\nOracle:";
const PLUS:&str="Name:Test Ice Chute
ManaCost:0
Types:Enchantment
R:Event$ Mill | ActiveZones$ Battlefield | ValidPlayer$ Player.Opponent | ReplaceWith$ More | Description$ Text.
SVar:More:DB$ ReplaceEffect | VarName$ Number | VarValue$ N
SVar:N:ReplaceCount$Number/Plus.2
Oracle:Text.";
const FOG:&str="Name:Test Deep Fog
ManaCost:0
Types:Enchantment
R:Event$ Moved | ActiveZones$ Battlefield | Destination$ Graveyard | ValidCard$ Card.!token+OppOwn | ReplaceWith$ Instead | Description$ Text.
SVar:Instead:DB$ ChangeZone | Hidden$ True | Origin$ All | Destination$ Exile | Defined$ ReplacedCard
Oracle:Text.";
fn scene(n: usize) -> Scenario {
    let mut sc = Scenario::new(
        GameConfig::commander(2),
        forge_test_catalog(
            &[
                SPELL,
                PLUS,
                FOG,
                "Name:Test Strike Basin
ManaCost:1
Types:Artifact
R:Event$ DamageDone | ActiveZones$ Battlefield | ValidTarget$ Player.Opponent | IsCombat$ True | ReplaceWith$ More | Description$ Text.
SVar:More:DB$ ReplaceEffect | VarName$ DamageAmount | VarValue$ N
SVar:N:ReplaceCount$DamageAmount/Plus.1
Oracle:Text.",
                "Name:Test Scrounger\nManaCost:0\nTypes:Creature Goblin\nPT:1/1\nK:Lifelink\nA:AB$ DealDamage | Cost$ 0 | ValidTgts$ Player | NumDmg$ 1 | SpellDescription$ Text.\nOracle:Text.",
                "Name:Test Sparrow\nManaCost:0\nTypes:Creature Bird\nPT:1/2\nOracle:",
                "Name:Test Tiny Stream\nManaCost:0\nTypes:Instant\nA:SP$ Mill | ValidTgts$ Player | NumCards$ 1 | SpellDescription$ Text.\nOracle:Text.",
            ],
            &[("test_bee", TOKEN)],
        ),
        2144,
    );
    sc.turn(A, Step::BeginningOfCombat);
    sc.library(A, "Island", 5);
    sc.library(B, "Forest", n);
    sc
}
fn swing(s: &mut Script) {
    s.pass_all();
    assert_eq!(s.kind(), ChoiceKind::DeclareAttackers);
    while s.kind() == ChoiceKind::DeclareAttackers {
        s.pick("attack", |_, o| {
            matches!(o, OptionDesc::Attack { defender: B, .. })
        });
    }
    s.pass_all().pass_all();
}
fn order(s: &mut Script, n: usize) {
    assert_eq!((s.who(), s.kind()), (B, ChoiceKind::OrderGraveyard));
    assert_eq!(s.options().len(), n);
    s.respond(Response::Order((0..n).rev().collect()));
}
fn bees(s: &Script) -> usize {
    s.st.zones
        .battlefield
        .iter()
        .filter(|&&id| s.name(id) == "Test Busy Bee")
        .count()
}
fn replace(s: &mut Script, from: ObjectId) {
    assert_eq!((s.who(), s.kind()), (B, ChoiceKind::ChooseReplacement));
    s.pick(
        "choose mill",
        |_, o| matches!(o,OptionDesc::Replacement{source,..} if *source==from),
    );
}
#[test]
fn combat_damage_is_replaced_without_prevention_or_lifelink() {
    let mut sc = scene(6);
    let source = sc.card(A, Battlefield, SOURCE);
    sc.card(A, Battlefield, RAIDER);
    sc.card(A, Battlefield, "Test Sparrow");
    sc.card(B, Library, RAIDER);
    let mut s = Script::new(sc.build());
    let text = rules_text(s.st.card_def(source)).join(" ");
    assert!(
        text.contains("combat damage")
            && text.contains("mills that many")
            && text.contains("exile"),
        "{text}"
    );
    swing(&mut s);
    assert_eq!((s.st.player(A).life, s.st.player(B).life), (40, 39));
    assert_eq!(s.count(|e| matches!(e, Event::DamageDealt { .. })), 1);
    assert_eq!(s.count(|e| matches!(e, Event::DamagePrevented { .. })), 0);
    assert_eq!(s.st.stack.len(), 1);
    assert!(s.find(B, Graveyard, RAIDER).is_some());
    s.pass_all();
    assert_eq!(bees(&s), 1);
    assert!(s.find(B, Exile, RAIDER).is_some());
}
#[test]
fn same_conversion_uses_one_mill_increase_and_never_exceeds_the_library() {
    for n in [3, 7] {
        let mut sc = scene(n);
        sc.cards(A, Battlefield, &[SOURCE, RAIDER, RAIDER, "Test Ice Chute"]);
        let mut s = Script::new(sc.build());
        swing(&mut s);
        order(&mut s, n.min(4));
        assert_eq!(s.st.zones.list(Graveyard, B).len(), n.min(4));
        assert_eq!(s.st.player(B).life, 40);
    }
}
#[test]
fn separate_conversions_share_no_cards_and_both_listeners_make_tokens() {
    let mut sc = scene(4);
    let sources = sc.cards(A, Battlefield, &[SOURCE, SOURCE]);
    sc.cards(A, Battlefield, &[RAIDER, RAIDER]);
    sc.card(B, Library, RAIDER);
    let mut s = Script::new(sc.build());
    swing(&mut s);
    replace(&mut s, sources[0]);
    let mut saved = Script::new(load_json(&save_json(&s.st)).unwrap());
    for g in [&mut s, &mut saved] {
        replace(g, sources[1]);
        order(g, 2);
        assert_eq!(g.st.zones.list(Library, B).len(), 3);
        assert_eq!(g.kind(), ChoiceKind::OrderTriggers);
        g.respond(Response::Order(vec![1, 0])).pass_all();
        assert!(g.find(B, Exile, RAIDER).is_some());
        g.pass_all();
        assert_eq!(bees(g), 2);
        assert_eq!(g.st.zones.exile.len(), 1);
    }
    assert_eq!(s.st.state_hash(), saved.st.state_hash());
}
#[test]
fn unrelated_mill_triggers_only_for_an_opponents_graveyard() {
    for (who, redirected) in [(A, false), (B, false), (B, true)] {
        let mut sc = scene(4);
        sc.card(A, Battlefield, SOURCE);
        sc.card(who, Library, RAIDER);
        sc.card(A, Hand, "Test Tiny Stream");
        if redirected {
            sc.card(A, Battlefield, "Test Deep Fog");
        }
        let mut s = Script::new(sc.build());
        s.cast("Test Tiny Stream").target_player(who).pass_all();
        assert_eq!(s.st.stack.len(), usize::from(who == B && !redirected));
        if !s.st.stack.is_empty() {
            s.pass_all();
        }
        assert_eq!(bees(&s), usize::from(who == B && !redirected));
    }
}
#[test]
fn other_players_sources_and_noncombat_damage_are_untouched() {
    for noncombat in [false, true] {
        let mut sc = scene(3);
        sc.card(if noncombat { A } else { B }, Battlefield, SOURCE);
        sc.card(A, Battlefield, RAIDER);
        let mut s = Script::new(sc.build());
        if noncombat {
            s.activate(RAIDER).target_player(B).pass_all();
        } else {
            swing(&mut s);
        }
        assert_eq!(s.st.player(A).life, 41);
        assert_eq!(s.st.player(B).life, 39);
        assert_eq!(s.st.zones.list(Library, B).len(), 3);
    }
}
#[test]
fn redirected_cards_still_consume_library_positions_for_simultaneous_mills() {
    let mut sc = scene(1);
    let sources = sc.cards(A, Battlefield, &[SOURCE, SOURCE]);
    sc.cards(A, Battlefield, &[RAIDER, RAIDER, "Test Deep Fog"]);
    sc.card(B, Library, RAIDER);
    let mut s = Script::new(sc.build());
    swing(&mut s);
    replace(&mut s, sources[0]);
    replace(&mut s, sources[1]);
    assert_eq!(s.st.zones.exile.len(), 2);
    assert!(s.st.zones.list(Library, B).is_empty() && s.st.stack.is_empty());
}
#[test]
fn cr_616_1_the_recipient_can_apply_a_damage_increase_first() {
    for first in [0, 1] {
        let mut sc = scene(4);
        let sources = sc.cards(A, Battlefield, &[SOURCE, "Test Strike Basin", RAIDER]);
        let mut s = Script::new(sc.build());
        swing(&mut s);
        replace(&mut s, sources[first]);
        if first == 1 {
            order(&mut s, 2);
        }
        assert_eq!(s.st.zones.list(Graveyard, B).len(), 1 + first);
        assert_eq!(s.st.player(B).life, 40);
    }
}
#[test]
fn refuse_mismatched_conversion_or_arrival() {
    let base = SPELL.replace(
        "DB$ Token | TokenScript$ test_bee | TokenOwner$ You",
        "DB$ GainLife | Defined$ You | LifeAmount$ 1",
    );
    assert!(forge_test_blockers(&base).is_empty());
    for (from, to) in [
        ("Defined$ ReplacedTarget", "Defined$ You"),
        ("ValidTarget$ Player", "ValidTarget$ Creature"),
        ("DamageAmount", "DamageAmount/Twice"),
        ("PerTarget", "PerSource"),
        ("Origin$ Library", "Origin$ Hand"),
    ] {
        assert!(
            !forge_test_blockers(&base.replace(from, to)).is_empty(),
            "{from}"
        );
    }
}
