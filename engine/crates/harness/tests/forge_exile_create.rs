//! D-1691. See docs/rules-notes/d1691-exile-create.md.
use card_model::{CounterKind, describe::rules_text_in};
use engine_core::{
    ChoiceKind, Event, GameConfig, ObjectId, OptionDesc, PlayerId, layers::chars,
    testing::Scenario, turn::Step, zones::Zone::*,
};
use harness::{forge_test_catalog, load_json, save_json, script::Script};

const A: PlayerId = PlayerId(0);
const B: PlayerId = PlayerId(1);
const C: PlayerId = PlayerId(2);
const NAME: &str = "Test Grove Warden";
const KEY: &str = "b_2_2_test_husk";
const HUSK: &str = "Name:Zombie Token\nManaCost:no cost\nTypes:Creature Zombie\nPT:2/2\nOracle:";
const SOURCE: &str = "Name:Test Grove Warden\nManaCost:1\nTypes:Creature Elf Zombie\nPT:3/3\n\
R:Event$ Moved | ActiveZones$ Battlefield | Origin$ Battlefield | Destination$ Graveyard | ValidLKI$ Creature.!token+OppCtrl | ReplaceWith$ Take | Description$ Text.\n\
SVar:Take:DB$ ChangeZone | Origin$ Battlefield | Destination$ Exile | SubAbility$ Spawn | Defined$ ReplacedCard\n\
SVar:Spawn:DB$ Token | TokenScript$ b_2_2_test_husk | TokenOwner$ You\n\
A:AB$ PutCounter | Cost$ 1 Sac<1/Elf.Other;Zombie.Other/a helper> | CounterType$ P1P1 | CounterNum$ 2 | SpellDescription$ Text.\nOracle:Text.";
const DOUBLE: &str = "Name:Test Grove Twins\nManaCost:1\nTypes:Enchantment\n\
R:Event$ CreateToken | ActiveZones$ Battlefield | ValidToken$ Card.YouCtrl | ReplaceWith$ More | Description$ Text.\n\
SVar:More:DB$ ReplaceToken | Type$ Amount\nOracle:Text.";
const OTHER: &str = "Name:Test Grove Relic\nManaCost:1\nTypes:Artifact\n\
R:Event$ Moved | ActiveZones$ Battlefield | Destination$ Graveyard | ValidCard$ Card | ReplaceWith$ Take | Description$ Text.\n\
SVar:Take:DB$ ChangeZone | Hidden$ True | Origin$ All | Destination$ Exile | Defined$ ReplacedCard\nOracle:Text.";
const ELF: &str = "Name:Test Grove Elf\nManaCost:0\nTypes:Creature Elf\nPT:1/1\nOracle:";
const BEAR: &str = "Name:Test Grove Bear\nManaCost:0\nTypes:Creature Bear\nPT:2/2\nOracle:";
const TWO: &str = "Name:Test Grove Caller\nManaCost:0\nTypes:Creature Elf Zombie\nPT:2/2\n\
A:AB$ GainLife | Cost$ Sac<1/CARDNAME> | LifeAmount$ 1 | SpellDescription$ Text.\nOracle:Text.";
const WATCH: &str = "Name:Test Grove Candle\nManaCost:1\nTypes:Enchantment\n\
T:Mode$ ChangesZone | Origin$ Battlefield | Destination$ Graveyard | ValidCard$ Creature | TriggerZones$ Battlefield | Execute$ Grieve | TriggerDescription$ Text.\n\
SVar:Grieve:DB$ GainLife | LifeAmount$ 1\nOracle:Text.";
const KILL: &str = "Name:Test Grove Chisel\nManaCost:0\nTypes:Instant\nA:SP$ Destroy | ValidTgts$ Creature | SpellDescription$ Text.\nOracle:Text.";
const SWEEP: &str = "Name:Test Grove Wind\nManaCost:0\nTypes:Sorcery\nA:SP$ DestroyAll | ValidCards$ Creature | SpellDescription$ Text.\nOracle:Text.";
const BOLT: &str = "Name:Test Grove Dart\nManaCost:0\nTypes:Instant\nA:SP$ DealDamage | ValidTgts$ Creature | NumDmg$ 2 | SpellDescription$ Text.\nOracle:Text.";
fn scene() -> Scenario {
    let mut sc = Scenario::new(
        GameConfig::free_for_all(3),
        forge_test_catalog(
            &[
                SOURCE, DOUBLE, OTHER, ELF, BEAR, TWO, KILL, SWEEP, BOLT, WATCH,
            ],
            &[(KEY, HUSK)],
        ),
        1691,
    );
    sc.turn(A, Step::PrecombatMain);
    for p in [A, B, C] {
        sc.library(p, "Forest", 6);
    }
    sc
}
fn tokens(s: &Script, p: PlayerId) -> Vec<ObjectId> {
    s.st.zones
        .battlefield
        .iter()
        .copied()
        .filter(|&id| s.st.object(id).is_token && chars(&s.st, id).controller == p)
        .collect()
}
#[test]
fn simultaneous_departures_still_create_for_each_opposing_nontoken() {
    let mut sc = scene();
    let source = sc.card(A, Battlefield, NAME);
    sc.card(A, Battlefield, "Test Grove Elf");
    sc.card(B, Battlefield, KEY);
    sc.card(B, Battlefield, "Test Grove Elf");
    sc.card(C, Battlefield, "Test Grove Bear");
    sc.card(A, Hand, "Test Grove Wind");
    let mut s = Script::new(sc.build());
    let cat = &s.st.catalog;
    let text = rules_text_in(s.st.card_def(source), &|key| {
        cat.find(key).map(|id| cat.get(id))
    })
    .join(" ");
    assert!(
        text.contains("nontoken")
            && text.contains("instead exile it and create")
            && text.contains("Zombie")
            && !text.contains("When you do"),
        "{text}"
    );
    s.cast("Test Grove Wind")
        .pay()
        .pass_all()
        .keep_graveyard_order();
    assert_eq!(s.kind(), ChoiceKind::Priority);
    assert!(s.st.stack.is_empty());
    assert!(s.find(A, Graveyard, NAME).is_some());
    assert!(s.find(A, Graveyard, "Test Grove Elf").is_some());
    assert!(s.find(B, Exile, "Test Grove Elf").is_some());
    assert!(s.find(C, Exile, "Test Grove Bear").is_some());
    assert_eq!(tokens(&s, A).len(), 2);
    assert_eq!(s.st.zones.battlefield.len(), 2);
}
#[test]
fn state_based_action_and_token_multiplier_use_the_replacements_controller() {
    let mut sc = scene();
    let source = sc.card(A, Battlefield, NAME);
    sc.st.objects.get_mut(&source).unwrap().controller = C;
    sc.card(C, Battlefield, "Test Grove Twins");
    let victim = sc.card(B, Battlefield, "Test Grove Bear");
    sc.card(A, Hand, "Test Grove Dart");
    let mut s = Script::new(sc.build());
    s.cast("Test Grove Dart")
        .target_object(victim)
        .pay()
        .pass_all();
    assert!(s.find(B, Exile, "Test Grove Bear").is_some());
    assert!(tokens(&s, A).is_empty());
    assert_eq!(tokens(&s, C).len(), 2);
    assert!(tokens(&s, C).iter().all(|&id| s.st.object(id).owner == C));
    assert_eq!(s.count(|e| matches!(e, Event::TokenCreated { .. })), 2);
}
#[test]
fn stolen_creatures_controller_chooses_the_only_replacement_that_applies() {
    for competitor in [NAME, "Test Grove Relic"] {
        for use_second in [true, false] {
            let mut sc = scene();
            let first = sc.card(A, Battlefield, NAME);
            let second = sc.card(C, Battlefield, competitor);
            let victim = sc.card(A, Battlefield, "Test Grove Elf");
            sc.st.objects.get_mut(&victim).unwrap().controller = B;
            sc.card(A, Hand, "Test Grove Chisel");
            let mut s = Script::new(sc.build());
            s.cast("Test Grove Chisel")
                .target_object(victim)
                .pay()
                .pass_all();
            assert_eq!((s.who(), s.kind()), (B, ChoiceKind::ChooseReplacement));
            assert_eq!(s.options().len(), 2);
            let mut restored = Script::new(load_json(&save_json(&s.st)).unwrap());
            let chosen = if use_second { second } else { first };
            for g in [&mut s, &mut restored] {
                g.pick(
                    "replacement",
                    |_, o| matches!(o,OptionDesc::Replacement{source,..} if *source==chosen),
                );
                assert!(g.find(A, Exile, "Test Grove Elf").is_some());
                assert_eq!(tokens(g, A).len(), usize::from(!use_second));
                assert_eq!(
                    tokens(g, C).len(),
                    usize::from(competitor == NAME && use_second)
                );
                assert!(g.st.stack.is_empty());
            }
            assert_eq!(s.st.state_hash(), restored.st.state_hash());
        }
    }
}
#[test]
fn either_subtype_can_pay_once_but_the_source_cannot_pay() {
    let mut sc = scene();
    let source = sc.card(A, Battlefield, NAME);
    sc.card(A, Battlefield, "Test Grove Bear");
    sc.card(A, Battlefield, "Forest");
    let elf = sc.card(A, Battlefield, "Test Grove Elf");
    let both = sc.card(A, Battlefield, "Test Grove Caller");
    let zombie = sc.card(A, Battlefield, KEY);
    let mut s = Script::new(sc.build());
    s.activate(NAME).pay();
    assert_eq!(s.kind(), ChoiceKind::Sacrifice);
    assert_eq!(
        s.options(),
        [elf, both, zombie].map(|card| OptionDesc::Card { card })
    );
    s.pick("token", |_, o| *o == OptionDesc::Card { card: zombie })
        .pass_all();
    assert!(tokens(&s, A).is_empty());
    assert_eq!(s.st.object(source).counters_of(CounterKind::PlusOne), 2);
}
#[test]
fn missing_or_modified_token_instructions_stay_blocked() {
    let blocked = |source: &str, tokens: bool| {
        let data = if tokens {
            vec![(KEY.to_owned(), HUSK.to_owned())]
        } else {
            vec![]
        };
        let lib =
            card_db::forge::Library::build(&[("test".to_owned(), source.to_owned())], &data, None);
        lib.blocked.contains_key(NAME)
    };
    assert!(!blocked(SOURCE, true));
    assert!(blocked(SOURCE, false));
    for bad in [
        SOURCE.replace("TokenOwner$ You", "TokenOwner$ Opponent"),
        SOURCE.replace("TokenOwner$ You", "TokenOwner$ You | TokenTapped$ True"),
        SOURCE.replace("TokenOwner$ You", "TokenOwner$ You | TokenAmount$ 2"),
        SOURCE.replace(
            "TokenOwner$ You",
            "TokenOwner$ You | ConditionPresent$ Card",
        ),
        SOURCE.replace("Destination$ Exile", "Destination$ Hand"),
        SOURCE.replace("Defined$ ReplacedCard", "Defined$ Self"),
        SOURCE.replace("ActiveZones$ Battlefield", "ActiveZones$ Command"),
    ] {
        assert!(blocked(&bad, true), "{bad}");
    }
}
#[test]
fn replacement_during_an_activation_creates_immediately_and_only_the_old_token_dies() {
    let mut sc = scene();
    sc.card(A, Battlefield, NAME);
    sc.card(A, Battlefield, "Test Grove Candle");
    sc.card(B, Battlefield, "Test Grove Caller");
    let old = sc.card(B, Battlefield, KEY);
    sc.card(A, Hand, "Test Grove Chisel");
    let mut s = Script::new(sc.build());
    let life = [A, B].map(|p| s.st.player(p).life);
    s.pass().activate("Test Grove Caller").pay();
    assert_eq!(s.st.stack.len(), 1);
    assert_eq!(s.st.player(B).life, life[1]);
    assert!(s.find(B, Exile, "Test Grove Caller").is_some());
    assert_eq!(tokens(&s, A).len(), 1);
    s.pass_all();
    assert_eq!(s.st.player(B).life, life[1] + 1);
    assert_eq!(s.st.player(A).life, life[0]);
    s.cast("Test Grove Chisel")
        .target_object(old)
        .pay()
        .pass_all();
    assert_eq!(s.st.stack.len(), 1);
    s.pass_all();
    assert_eq!(s.st.player(A).life, life[0] + 1);
    assert_eq!(tokens(&s, A).len(), 1);
}
