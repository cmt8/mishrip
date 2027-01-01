//! D-1847. One exile group, two independent uses of its creature cards.
use card_model::{AbilityDef, describe::rules_text};
use engine_core::{
    ChoiceKind, GameConfig, ObjectId, OptionDesc, PlayerId, Response, layers::chars,
    objects::MergedPart, stack::Target, testing::Scenario, turn::Step, zones::Zone::*,
};
use harness::{forge_test_blockers, forge_test_catalog, load_json, save_json, script::Script};
const A: PlayerId = PlayerId(0);
const B: PlayerId = PlayerId(1);
const NAME: &str = "Test Lantern Collector";
const HOST: &str = "Name:Test Lantern Collector\nManaCost:3\nTypes:Creature Bird\nPT:2/3\n\
T:Mode$ ChangesZone | Origin$ Battlefield | Destination$ Graveyard | ValidCard$ Creature.OppCtrl+!token | TriggerZones$ Battlefield | Execute$ Catch | TriggerDescription$ Text.\n\
SVar:Catch:DB$ ChangeZone | Defined$ TriggeredNewCardLKICopy | Origin$ Graveyard | Destination$ Exile\n\
A:AB$ PutCounter | Cost$ U ExiledMoveToGrave<1/Creature.ExiledWithSource> | CounterType$ P1P1 | CounterNum$ 1 | SubAbility$ Study | SpellDescription$ Text.\n\
SVar:Study:DB$ Draw\n\
A:AB$ ChangeZone | Cost$ X U | Origin$ Exile | Destination$ Battlefield | Tapped$ True | ValidTgts$ Creature.ExiledWithSource+cmcEQX | GainControl$ True | SpellDescription$ Text.\n\
SVar:X:Count$xPaid\nOracle:Put target creature card with mana value X exiled with this creature onto the battlefield tapped under your control.";
const BIG: &str = "Name:Test Shiny Fox\nManaCost:2\nTypes:Creature Fox\nPT:2/1\nOracle:";
const SMALL: &str = "Name:Test Silky Cat\nManaCost:0\nTypes:Creature Cat\nPT:1/2\nOracle:";
const ZAP: &str = "Name:Test Final Bell\nManaCost:0\nTypes:Instant\nA:SP$ Destroy | ValidTgts$ Creature | SpellDescription$ Text.\nOracle:Text.";
const HIDE: &str = "Name:Test Silent Rain\nManaCost:0\nTypes:Instant\nA:SP$ Manifest | SpellDescription$ Text.\nOracle:Text.";
const SHIFT: &str = "Name:Test Grey Gate\nManaCost:0\nTypes:Instant\nA:SP$ ChangeZone | ValidTgts$ Card | Origin$ Graveyard | Destination$ Exile | SpellDescription$ Text.\nOracle:Text.";
const FOG: &str = "Name:Test Pale Fog\nManaCost:1\nTypes:Instant\nA:SP$ GainLife | LifeAmount$ 1 | SpellDescription$ Text.\nOracle:Text.";

const FIELD: &str = "Name:Test Still Waters\nManaCost:0\nTypes:Enchantment\n\
R:Event$ Moved | ActiveZones$ Battlefield | Destination$ Graveyard | ValidCard$ Card | ReplaceWith$ Send | Description$ Text.\n\
SVar:Send:DB$ ChangeZone | Hidden$ True | Origin$ All | Destination$ Exile | Defined$ ReplacedCard\nOracle:If a card or token would be put into a graveyard from anywhere, exile it instead.";

fn scene(mana: usize) -> (Scenario, ObjectId) {
    assert_eq!(forge_test_blockers(HOST), Vec::<String>::new());
    let mut sc = Scenario::new(
        GameConfig::commander(2),
        forge_test_catalog(&[HOST, BIG, SMALL, ZAP, HIDE, SHIFT, FOG, FIELD], &[]),
        1847,
    );
    sc.turn(A, Step::PrecombatMain);
    for p in [A, B] {
        sc.library(p, "Test Pale Fog", 8);
    }
    let host = sc.card(A, Battlefield, NAME);
    for _ in 0..mana {
        sc.card(A, Battlefield, "Island");
    }
    sc.cards(
        A,
        Hand,
        &[
            "Test Final Bell",
            "Test Final Bell",
            "Test Final Bell",
            "Test Grey Gate",
            "Test Still Waters",
            NAME,
        ],
    );
    sc.card(B, Exile, "Test Shiny Fox");
    sc.card(A, Exile, "Test Silky Cat");
    (sc, host)
}

fn offered(s: &Script, option: &OptionDesc, host: ObjectId, cost_payment: bool) -> bool {
    matches!(option,OptionDesc::ActivateAbility{source,ability} if *source==host &&
        matches!(s.st.catalog.ability(*ability),AbilityDef::Activated{cost,..} if cost.process_linked_creature==cost_payment))
}

fn linked(mana: usize) -> (Script, ObjectId, ObjectId, ObjectId) {
    let (mut sc, host) = scene(mana);
    let big = sc.card(B, Battlefield, "Test Shiny Fox");
    let small = sc.card(B, Battlefield, "Test Silky Cat");
    let mut s = Script::new(sc.build());
    assert!(!s.has(|_, o| matches!(o, OptionDesc::ActivateAbility { .. })));
    let text = rules_text(s.st.card_def(host)).join(" ");
    assert!(
        text.contains("target creature card with mana value X exiled with")
            && text.contains("into its owner's graveyard")
            && text.contains("under your control"),
        "{text}"
    );
    for id in [big, small] {
        s.cast("Test Final Bell")
            .target_object(id)
            .pass_all()
            .pass_all();
    }
    let ex = &s.st.zones.exile;
    assert_eq!(ex.len(), 4);
    let (big, small) = (ex[2], ex[3]);
    (s, host, big, small)
}

#[test]
fn cr_601_2h_choose_untargeted_card_after_mana_and_pay_before_resolution() {
    let (mut s, host, big, small) = linked(4);
    s.pick("use link", |s, o| offered(s, o, host, true));
    assert_eq!(s.kind(), ChoiceKind::PayMana);
    s.pay();
    assert_eq!(s.kind(), ChoiceKind::ProcessLinkedCreature);
    assert_eq!(
        s.options(),
        [
            OptionDesc::Card { card: big },
            OptionDesc::Card { card: small }
        ]
    );
    let mut saved = Script::new(load_json(&save_json(&s.st)).unwrap());
    let mark = s.events.len();
    for g in [&mut s, &mut saved] {
        g.pick("small", |_, o| *o == OptionDesc::Card { card: small });
        assert_eq!(g.st.stack.len(), 1);
        assert!(g.find(B, Graveyard, "Test Silky Cat").is_some());
        assert_eq!(chars(&g.st, host).power, Some(2));
        g.pass_all();
        assert_eq!(chars(&g.st, host).power, Some(3));
        assert!(g.find(A, Hand, "Test Pale Fog").is_some());
        g.pick("return", |s, o| offered(s, o, host, false));
        assert_eq!(g.options(), [OptionDesc::AnnounceX { value: 2 }]);
        g.x(2);
        assert_eq!(
            g.options(),
            [OptionDesc::Target {
                target: Target::Object(big)
            }]
        );
        g.target_object(big)
            .pay()
            .cast("Test Final Bell")
            .target_object(host)
            .pass_all()
            .pass_all();
        let card = g.find(B, Battlefield, "Test Shiny Fox").unwrap();
        assert_eq!(g.st.object(card).owner, B);
        assert_eq!(chars(&g.st, card).controller, A);
        assert!(g.st.object(card).tapped);
    }
    assert_eq!(s.st.state_hash(), saved.st.state_hash());
    assert_eq!(&s.events[mark..], saved.events);
}

#[test]
fn cr_607_2a_zero_or_affordable_x_and_loss_of_the_target() {
    for mana in [2, 3] {
        let (mut s, host, _, small) = linked(mana);
        s.pick("return", |s, o| offered(s, o, host, false));
        assert_eq!(s.options().len(), if mana == 2 { 1 } else { 2 });
        s.x(0).target_object(small).pay();
        s.pick("process in response", |s, o| offered(s, o, host, true))
            .pay()
            .pick("small", |_, o| *o == OptionDesc::Card { card: small });
        s.pass_all().pass_all();
        assert!(s.find(B, Graveyard, "Test Silky Cat").is_some());
        assert!(s.find(B, Battlefield, "Test Silky Cat").is_none());
    }
}

#[test]
fn cr_400_7_new_host_foreign_exile_and_a_noncreature_in_exile_do_not_qualify() {
    let (mut sc, _) = scene(6);
    let big = sc.card(B, Battlefield, "Test Shiny Fox");
    sc.card(B, Hand, "Test Silent Rain");
    let mut s = Script::new(sc.build());
    s.cast("Test Final Bell").target_object(big).pass_all();
    let dead = s.find(B, Graveyard, "Test Shiny Fox").unwrap();
    s.cast("Test Grey Gate")
        .target_object(dead)
        .pass_all()
        .pass_all();
    assert!(!s.has(|_, o| matches!(o, OptionDesc::ActivateAbility { .. })));
    s.pass().cast("Test Silent Rain").pass_all();
    let hidden = *s
        .st
        .zones
        .battlefield
        .iter()
        .find(|&&id| s.st.object(id).face_down.is_some())
        .unwrap();
    s.cast("Test Final Bell")
        .target_object(hidden)
        .pass_all()
        .pass_all();
    assert!(s.find(B, Exile, "Test Pale Fog").is_some());
    assert!(!s.has(|_, o| matches!(o, OptionDesc::ActivateAbility { .. })));
    let (mut s, original, _, _) = linked(6);
    s.cast(NAME).pay().pass_all();
    assert!(s.has(|s, o| offered(s, o, original, true)));
    assert!(!s.has(|_, o| matches!(o,OptionDesc::ActivateAbility{source,..} if *source!=original)));
}

#[test]
fn one_death_exiles_both_component_cards() {
    let (mut sc, host) = scene(3);
    let big = sc.card(B, Battlefield, "Test Shiny Fox");
    let small = sc.card(B, Battlefield, "Test Silky Cat");
    let component = MergedPart::of(sc.st.object(small));
    sc.st.zones.battlefield.retain(|&p| p != small);
    sc.st.objects.remove(&small);
    sc.st.objects.get_mut(&big).unwrap().merged.push(component);
    let mut s = Script::new(sc.build());
    s.cast("Test Final Bell")
        .target_object(big)
        .pass_all()
        .respond(Response::Order(vec![0, 1]));
    assert_eq!(s.st.stack.len(), 1);
    s.pass_all()
        .pick("use link", |s, o| offered(s, o, host, true))
        .pay();
    assert_eq!(s.kind(), ChoiceKind::ProcessLinkedCreature);
    assert_eq!(s.options().len(), 2);
}

#[test]
fn unsupported_links_remain_blocked() {
    for (from, to) in [
        ("Creature.ExiledWithSource>", "Card.ExiledWithSource>"),
        ("1/Creature", "2/Creature"),
        ("!token", "token"),
        ("cmcEQX", "cmcLEX"),
        ("Tapped$ True", "Tapped$ False"),
        ("GainControl$ True", "GainControl$ False"),
    ] {
        assert!(
            !forge_test_blockers(&HOST.replace(from, to)).is_empty(),
            "{to}"
        );
    }
}

#[test]
fn cr_118_11_redirecting_the_cost_loses_the_link_but_still_pays() {
    let (mut s, host, big, small) = linked(3);
    s.cast("Test Still Waters").pass_all();
    s.pick("process", |s, o| offered(s, o, host, true))
        .pay()
        .pick("small", |_, o| *o == OptionDesc::Card { card: small });
    assert!(!s.st.zones.exile.contains(&small));
    assert!(s.find(B, Exile, "Test Silky Cat").is_some());
    assert!(s.find(B, Graveyard, "Test Silky Cat").is_none());
    s.pass_all();
    assert_eq!(chars(&s.st, host).power, Some(3));
    s.pick("again", |s, o| offered(s, o, host, true)).pay();
    assert_eq!(s.options(), [OptionDesc::Card { card: big }]);
}
