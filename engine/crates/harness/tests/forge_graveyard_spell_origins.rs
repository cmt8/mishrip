//! D-2280. See docs/rules-notes/d2280-graveyard-spell-origins.md.
use card_model::describe::rules_text;
use engine_core::{
    ChoiceKind, GameConfig, ObjectId, OptionDesc, PlayerId, Response,
    players::{CastTime, may_begin_to_cast},
    testing::Scenario,
    turn::Step,
    zones::Zone::*,
};
use harness::{forge_test_blockers, forge_test_catalog, load_json, save_json, script::Script};

const A: PlayerId = PlayerId(0);
const B: PlayerId = PlayerId(1);
const NAME: &str = "Test Crypt Captain";
const CAPTAIN:&str="Name:Test Crypt Captain
ManaCost:0
Types:Creature Zombie Knight
PT:3/4
S:Mode$ Continuous | Affected$ Card.Self | MayPlay$ True | AffectedZone$ Graveyard | EffectZone$ Graveyard
S:Mode$ CantBeCast | ValidCard$ Card.Self | Origin$ Exile,Hand,Library,Command | EffectZone$ Graveyard,Hand,Library,Command,Stack
S:Mode$ Continuous | Affected$ Knight.YouCtrl | ValidAfterStack$ Spell.Knight | MayPlay$ True | EffectZone$ Battlefield | AffectedZone$ Graveyard
T:Mode$ ChangesZone | Origin$ Battlefield | Destination$ Graveyard | ValidCard$ Card.Self | Execute$ Loss | TriggerDescription$ Text.
SVar:Loss:DB$ LoseLife | Defined$ You | LifeAmount$ 2
Oracle:You may cast this creature from your graveyard, but not from anywhere else.";
const GUIDE:&str="Name:Test Fox Guide
ManaCost:1
Types:Creature Fox
PT:1/2
S:Mode$ Continuous | Affected$ Land.YouOwn,Fox.YouOwn | ValidAfterStack$ Spell.Fox | MayPlay$ True | AffectedZone$ Graveyard
T:Mode$ ChangesZone | Origin$ Battlefield | Destination$ Graveyard | ValidCard$ Fox.YouCtrl+Other | Execute$ Sink | TriggerDescription$ Text.
SVar:Sink:DB$ ChangeZone | Defined$ TriggeredNewCardLKICopy | Origin$ Graveyard | Destination$ Library | LibraryPosition$ -1 | SubAbility$ Mill
SVar:Mill:DB$ Mill | NumCards$ 2
Oracle:Text.";
const MODAL: &str = "Name:Test Cold Vigil
ManaCost:0
Types:Sorcery
A:SP$ Draw | SpellDescription$ Text.
AlternateMode:Modal
Oracle:Text.

ALTERNATE

Name:Test Cold Rider
ManaCost:0
Types:Creature Knight
PT:1/2
Oracle:";
const SIGIL: &str = "Name:Test Saddle Sigil\nManaCost:0\nTypes:Kindred Instant Knight\nA:SP$ GainLife | LifeAmount$ 1 | SpellDescription$ Text.\nOracle:Text.";
const CHANGELING: &str = "Name:Test Wax Figure\nManaCost:0\nTypes:Creature Shapeshifter\nPT:2/2\nK:Changeling\nOracle:Changeling";
const FOX: &str = "Name:Test Red Fox\nManaCost:0\nTypes:Creature Fox\nPT:1/1\nOracle:";
const MOUSE: &str =
    "Name:Test Green Mouse\nManaCost:2\nTypes:Creature Mouse\nPT:1/1\nK:Mutate:1\nOracle:Text.";
const KILL: &str = "Name:Test Blade\nManaCost:0\nTypes:Instant\nA:SP$ Destroy | ValidTgts$ Creature | SpellDescription$ Text.\nOracle:Text.";
const EXILE: &str = "Name:Test Send Away\nManaCost:0\nTypes:Instant\nA:SP$ ChangeZone | Origin$ Graveyard | Destination$ Exile | ValidTgts$ Card | SpellDescription$ Text.\nOracle:Text.";
const COPY: &str = "Name:Test Spell Mirror\nManaCost:0\nTypes:Instant\nA:SP$ CopySpellAbility | ValidTgts$ Creature.YouCtrl | TargetType$ Spell | SpellDescription$ Text.\nOracle:Copy target creature spell you control.";
const CLONE: &str = "Name:Test Glass Mirror\nManaCost:2\nTypes:Creature Shapeshifter\nPT:1/4\nA:AB$ Clone | Cost$ 0 | ValidTgts$ Creature | SpellDescription$ Text.\nOracle:Text.";
const TAKE: &str = "Name:Test Theft\nManaCost:0\nTypes:Instant\nA:SP$ GainControl | ValidTgts$ Creature | SpellDescription$ Text.\nOracle:Text.";

fn scene() -> Scenario {
    let mut sc = Scenario::new(
        GameConfig::commander(2),
        forge_test_catalog(
            &[
                CAPTAIN, GUIDE, MODAL, SIGIL, CHANGELING, FOX, MOUSE, KILL, EXILE, COPY, CLONE,
                TAKE,
            ],
            &[],
        ),
        2280,
    );
    for p in [A, B] {
        sc.library(p, "Island", 10);
    }
    sc.turn(A, Step::PostcombatMain);
    sc
}
fn options(s: &Script) -> Vec<(ObjectId, u8)> {
    s.options()
        .iter()
        .filter_map(|o| match o {
            OptionDesc::ZoneCast { card, face, .. } => Some((*card, *face)),
            _ => None,
        })
        .collect()
}
fn cast(s: &mut Script, id: ObjectId) {
    s.pick(
        "graveyard",
        |_, o| matches!(o,OptionDesc::ZoneCast{card,..}if *card==id),
    )
    .pay()
    .pass_all();
}

#[test]
fn even_casting_during_resolution_needs_the_casters_own_graveyard() {
    let mut sc = scene();
    let commander = sc.commander(A, Command, NAME);
    let hand = sc.card(A, Hand, NAME);
    let library = sc.card(A, Library, NAME);
    let exile = sc.card(A, Exile, NAME);
    let theirs = sc.card(B, Graveyard, NAME);
    let s = Script::new(sc.build());
    assert!(!s.can_cast(NAME));
    for card in [commander, hand, library, exile, theirs] {
        assert!(!may_begin_to_cast(&s.st, A, card, 0, CastTime::Resolving));
    }
    assert!(may_begin_to_cast(&s.st, B, theirs, 0, CastTime::Resolving));
}

#[test]
fn copied_spell_is_not_cast_and_creates_a_second_source() {
    let mut sc = scene();
    let captain = sc.card(A, Graveyard, NAME);
    sc.card(A, Hand, "Test Spell Mirror");
    sc.card(A, Graveyard, "Test Cold Vigil");
    let mut s = Script::new(sc.build());
    let text = rules_text(s.st.card_def(captain)).join(" ");
    assert!(
        text.contains("except your graveyard")
            && text.contains("cast Knight spells from your graveyard"),
        "{text}"
    );
    assert!(options(&s).is_empty());
    s.cast(NAME)
        .cast("Test Spell Mirror")
        .target(NAME)
        .pass_all();
    assert_eq!(s.st.stack.len(), 2);
    s.pass_all().pass_all();
    assert_eq!(options(&s).len(), 2);
}

#[test]
fn clone_uses_its_controllers_graveyard_and_proposed_face_without_a_use_limit() {
    let mut sc = scene();
    let captain = sc.card(B, Battlefield, NAME);
    let mirror = sc.card(A, Battlefield, "Test Glass Mirror");
    sc.card(B, Graveyard, "Test Saddle Sigil");
    sc.card(A, Graveyard, "Test Red Fox");
    let modal = sc.card(A, Graveyard, "Test Cold Vigil");
    let changeling = sc.card(A, Graveyard, "Test Wax Figure");
    let sigil = sc.card(A, Graveyard, "Test Saddle Sigil");
    sc.card(A, Hand, "Test Blade");
    let mut s = Script::new(sc.build());
    assert!(options(&s).is_empty());
    s.activate("Test Glass Mirror")
        .target_object(captain)
        .pass_all();
    let choices = options(&s);
    assert_eq!(choices.len(), 3, "{choices:?}");
    assert!(
        choices.contains(&(modal, 1))
            && choices.contains(&(changeling, 0))
            && choices.contains(&(sigil, 0))
    );
    let mut replay = Script::new(load_json(&save_json(&s.st)).unwrap());
    for g in [&mut s, &mut replay] {
        cast(g, modal);
        cast(g, changeling);
        g.cast("Test Blade").target_object(mirror);
        assert_eq!(options(g), [(sigil, 0)]);
        g.pass_all().pass_all();
        assert!(options(g).is_empty());
    }
    assert_eq!(s.st.state_hash(), replay.st.state_hash());
}

fn milled(s: &Script, p: PlayerId) -> usize {
    s.st.objects
        .values()
        .filter(|o| o.owner == p && o.zone == Graveyard && s.name(o.id) == "Island")
        .count()
}

#[test]
fn separate_land_permission_and_the_card_owners_library() {
    for remove in [false, true] {
        let mut sc = scene();
        sc.card(A, Battlefield, "Test Fox Guide");
        let fox = sc.card(B, Battlefield, "Test Red Fox");
        sc.card(A, Graveyard, "Test Red Fox");
        let land = sc.card(A, Graveyard, "Forest");
        sc.card(A, Graveyard, "Plains");
        sc.cards(A, Hand, &["Test Blade", "Test Theft", "Test Send Away"]);
        let mut s = Script::new(sc.build());
        s.pick("play land", |_, o| {
            *o == OptionDesc::PlayLand { card: land }
        });
        assert!(!s.has(|_, o| matches!(o, OptionDesc::PlayLand { .. })));
        assert_eq!(options(&s).len(), 1);
        s.cast("Test Theft")
            .target_object(fox)
            .pass_all()
            .cast("Test Blade")
            .target_object(fox)
            .pass_all();
        if remove {
            let card = s.find(B, Graveyard, "Test Red Fox").unwrap();
            s.cast("Test Send Away").target_object(card).pass_all();
        }
        s.pass_all().keep_graveyard_order();
        assert!(
            s.find(B, if remove { Exile } else { Library }, "Test Red Fox")
                .is_some()
        );
        assert_eq!((milled(&s, A), milled(&s, B)), (2, 0));
    }
}

#[test]
fn each_component_goes_on_the_bottom_before_one_mill() {
    let mut sc = scene();
    sc.card(A, Battlefield, "Test Fox Guide");
    let fox = sc.card(A, Battlefield, "Test Red Fox");
    sc.card(A, Battlefield, "Forest");
    sc.cards(A, Hand, &["Test Blade", "Test Green Mouse"]);
    let mut s = Script::new(sc.build());
    s.cast_with("Test Green Mouse")
        .target_object(fox)
        .pay()
        .pass_all()
        .pick("below", |_, o| *o == OptionDesc::Mutate { above: false })
        .cast("Test Blade")
        .target_object(fox)
        .pass_all()
        .respond(Response::Order(vec![0, 1]))
        .pass_all();
    assert_eq!((s.kind(), s.who()), (ChoiceKind::OrderBottom, A));
    assert_eq!(milled(&s, A), 0);
    s.respond(Response::Order(vec![1, 0]))
        .keep_graveyard_order();
    assert!(s.find(A, Library, "Test Red Fox").is_some());
    assert!(s.find(A, Library, "Test Green Mouse").is_some());
    assert_eq!(milled(&s, A), 2);
}

#[test]
fn reject_mismatched_subtype_limits_and_ambiguous_restrictions() {
    for bad in [
        CAPTAIN.replace("Exile,Hand", "Hand"),
        CAPTAIN.replace("but not from anywhere else", "without paying its mana cost"),
        CAPTAIN
            .lines()
            .filter(|s| !s.contains("Affected$ Card.Self"))
            .collect::<Vec<_>>()
            .join("\n"),
        CAPTAIN.replace("Spell.Knight", "Spell.Fox"),
        GUIDE.replace("Spell.Fox", "Spell.Fox | MayPlayLimit$ 1"),
        GUIDE.replace("Land.YouOwn", "Land.OppOwn"),
    ] {
        assert!(!forge_test_blockers(&bad).is_empty(), "{bad}");
    }
}
