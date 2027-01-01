//! D-1394. See docs/rules-notes/d1394-local-type-choice.md.
use card_model::Keyword;
use engine_core::{
    ChoiceKind, GameConfig, OptionDesc, PlayerId, Response, layers::chars, testing::Scenario,
    turn::Step, zones::Zone::*,
};
use harness::{forge_test_blockers, forge_test_catalog, script::Script};

const A: PlayerId = PlayerId(0);
const B: PlayerId = PlayerId(1);
const FOX: &str = "Name:Test Kit\nManaCost:0\nTypes:Creature Fox\nPT:2/2\nOracle:Text.";
const CLAN: &str = "Name:Test Den\nManaCost:0\nTypes:Kindred Artifact Fox\nOracle:Text.";
const ALL: &str = "Name:Test Many\nManaCost:0\nTypes:Creature Shapeshifter\nPT:1/1\nK:Changeling\nOracle:Changeling";
const KILL: &str = "Name:Test Erase\nManaCost:0\nTypes:Instant\nA:SP$ Destroy | ValidTgts$ Creature | SpellDescription$ Text.\nOracle:Destroy target creature.";
const COPY: &str = "Name:Test Lens\nManaCost:0\nTypes:Artifact\nA:AB$ CopySpellAbility | Cost$ T | TargetType$ Triggered | ValidTgts$ Card,Emblem | SpellDescription$ Text.\nOracle:Copy target triggered ability.";
const CHOOSE: &str =
    "SVar:Pick:DB$ ChooseType | Defined$ You | Type$ Creature | SubAbility$ Result";
const ENTER: &str = "T:Mode$ ChangesZone | Origin$ Any | Destination$ Battlefield | ValidCard$ Card.Self | Execute$ Pick | TriggerDescription$ Text.";
const COUNT: &str = "SVar:N:Count$Valid Creature.ChosenType+YouCtrl";

fn ward() -> String {
    format!(
        "Name:Test Watch\nManaCost:0\nTypes:Creature Fox\nPT:2/3\n{ENTER}\n{CHOOSE}\n\
    SVar:Result:DB$ PumpAll | ValidCards$ Permanent.YouCtrl+Other+ChosenType | KW$ Hexproof & Indestructible\n\
    Oracle:When this creature enters, choose a creature type. Other permanents you control of that type gain hexproof and indestructible until end of turn."
    )
}

fn scenario(card: &str) -> Scenario {
    let tokens = [(
        "test_gem",
        "Name:Test Gem\nManaCost:no cost\nTypes:Artifact\nColors:colorless\nOracle:",
    )];
    let mut sc = Scenario::new(
        GameConfig::commander(2),
        forge_test_catalog(
            &[
                FOX,
                CLAN,
                ALL,
                COPY,
                KILL,
                card,
                "Name:Test Dove\nManaCost:0\nTypes:Creature Bird\nPT:1/1\nOracle:Text.",
            ],
            &tokens,
        ),
        1394,
    );
    for p in [A, B] {
        sc.library(p, "Forest", 10);
    }
    sc
}

fn choose(s: &mut Script, p: PlayerId, ty: &str) {
    assert_eq!(s.who(), p);
    assert!(
        matches!(s.kind(), ChoiceKind::Choose { .. }),
        "{:?}",
        s.kind()
    );
    s.pick(
        "type",
        |_, o| matches!(o,OptionDesc::CreatureType{name} if name.name()==ty),
    );
}

#[test]
fn the_grant_covers_other_permanents_of_that_type_and_no_later_arrivals() {
    let mut sc = scenario(&ward());
    sc.cards(A, Hand, &["Test Watch", "Test Kit"]);
    let den = sc.card(A, Battlefield, "Test Den");
    let theirs = sc.card(B, Battlefield, "Test Kit");
    let many = sc.card(A, Battlefield, "Test Many");
    let mut s = Script::new(sc.build());
    s.cast("Test Watch").pay().pass_all();
    let source = s.find(A, Battlefield, "Test Watch").unwrap();
    assert!(s.st.object(source).chosen.is_empty());
    s.pass_all();
    choose(&mut s, A, "Fox");
    assert!(s.st.object(source).chosen.is_empty());
    s.cast("Test Kit").pay().pass_all();
    let late = s.find(A, Battlefield, "Test Kit").unwrap();
    for id in [den, many, theirs, late, source] {
        let c = chars(&s.st, id);
        let expected = [den, many].contains(&id);
        assert_eq!(c.has(Keyword::Hexproof), expected);
        assert_eq!(c.has(Keyword::Indestructible), expected);
    }
}

#[test]
fn trigger_copies_choose_separately_after_source_loss() {
    let reader = format!(
        "Name:Test Reader\nManaCost:0\nTypes:Creature Fox\nPT:2/2\n{ENTER}\n{CHOOSE}\n\
        SVar:Result:DB$ Draw | NumCards$ N\n{COUNT}\n\
        Oracle:When this creature enters, choose a creature type. Draw a card for each creature you control of that type."
    );
    let mut sc = scenario(&reader);
    sc.cards(A, Hand, &["Test Reader", "Test Erase"]);
    sc.cards(A, Battlefield, &["Test Kit", "Test Den"]);
    sc.cards(B, Battlefield, &["Test Lens", "Test Kit", "Test Many"]);
    let mut s = Script::new(sc.build());
    s.cast("Test Reader").pay().pass_all();
    let original = s.st.stack[0].id;
    s.cast("Test Erase")
        .target("Test Reader")
        .pay()
        .pass_all()
        .pass();
    s.activate("Test Lens")
        .target_object(original)
        .pay()
        .pass_all()
        .pass_all();
    choose(&mut s, B, "Bird");
    assert_eq!(s.st.zones.hands[1].len(), 1);
    s.pass_all();
    choose(&mut s, A, "Fox");
    assert_eq!(s.st.zones.hands[0].len(), 1);
}

#[test]
fn a_combat_reward_counts_just_the_matching_creatures_and_accepts_an_absent_type() {
    let blade = format!(
        "Name:Test Bell\nManaCost:0\nTypes:Artifact Equipment\nK:Equip:1\n\
        T:Mode$ DamageDone | ValidSource$ Creature.EquippedBy | ValidTarget$ Player | CombatDamage$ True | Execute$ Pick | TriggerZones$ Battlefield | TriggerDescription$ Text.\n\
        {CHOOSE}\nSVar:Result:DB$ Token | TokenAmount$ N | TokenScript$ test_gem | TokenOwner$ You\n{COUNT}\n\
        Oracle:Whenever equipped creature deals combat damage to a player, choose a creature type. Create a Gem token for each creature you control of that type.\\nEquip {{1}}"
    );
    for (ty, expected) in [("Fox", 2), ("Bird", 0)] {
        let mut sc = scenario(&blade);
        let bell = sc.card(A, Battlefield, "Test Bell");
        let host = sc.card(A, Battlefield, "Test Kit");
        sc.attach(bell, host);
        sc.cards(A, Battlefield, &["Test Kit", "Test Den"]);
        sc.card(B, Battlefield, "Test Kit");
        sc.turn(A, Step::BeginningOfCombat);
        let mut s = Script::new(sc.build());
        for _ in 0..40 {
            match s.kind(){
                ChoiceKind::Priority=>s.pass(),
                ChoiceKind::DeclareAttackers if s.options().iter().any(|o|matches!(o,OptionDesc::Attack{attacker,..} if *attacker==host))=>s.pick("attack",|_,o|matches!(o,OptionDesc::Attack{attacker,defender:B} if *attacker==host)),
                ChoiceKind::DeclareAttackers|ChoiceKind::DeclareBlockers=>s.respond(Response::Pick(vec![])),
                ChoiceKind::Choose{..}=>break,
                other=>panic!("{other:?}"),
            };
        }
        choose(&mut s, A, ty);
        assert_eq!(
            s.st.zones
                .battlefield
                .iter()
                .filter(|&&id| s.st.object(id).is_token)
                .count(),
            expected
        );
    }
}

#[test]
fn a_death_trigger_can_choose_a_new_type_and_shuffle_the_source_too() {
    let guide = format!(
        "Name:Test Guide\nManaCost:0\nTypes:Creature Fox\nPT:2/3\n{}\n{CHOOSE}\n\
        SVar:Result:DB$ ChangeZoneAll | ChangeType$ Creature.ChosenType+YouOwn | Origin$ Graveyard | Destination$ Library | Shuffle$ True\n\
        Oracle:When this creature dies, choose a creature type. Shuffle all creature cards of that type from your graveyard into your library.",
        ENTER.replace(
            "Any | Destination$ Battlefield",
            "Battlefield | Destination$ Graveyard"
        )
    );
    let mut sc = scenario(&guide);
    sc.card(A, Hand, "Test Erase");
    sc.card(A, Battlefield, "Test Guide");
    sc.cards(A, Graveyard, &["Test Kit", "Test Den"]);
    sc.card(B, Graveyard, "Test Kit");
    let mut s = Script::new(sc.build());
    s.cast("Test Erase")
        .target("Test Guide")
        .pay()
        .pass_all()
        .pass_all();
    choose(&mut s, A, "Fox");
    assert!(s.find(A, Library, "Test Guide").is_some());
    assert!(s.find(A, Library, "Test Kit").is_some());
    assert!(s.find(B, Graveyard, "Test Kit").is_some());
    assert!(s.find(A, Graveyard, "Test Den").is_some());
}

#[test]
fn restricted_choices_and_other_links_remain_blocked() {
    let card = ward();
    assert!(forge_test_blockers(&card).is_empty());
    for bad in [
        card.replace("Type$ Creature","Type$ Creature | Exclude$ Fox"),
        card.replace("Defined$ You","Defined$ Opponent"),
        card.replace("ChosenType","Fox"),
        card.replace("Oracle:", "S:Mode$ Continuous | Affected$ Creature.ChosenType | AddPower$ 1 | Description$ Text.\nOracle:"),
    ]{
        assert!(!forge_test_blockers(&bad).is_empty(),"{bad}");
    }
}

#[test]
fn the_type_of_your_choice_can_reach_both_players_creatures() {
    let spell = "Name:Test Parade\nManaCost:0\nTypes:Sorcery\n\
        A:SP$ ChooseType | Defined$ You | Type$ Creature | SubAbility$ Grant | SpellDescription$ Text.\n\
        SVar:Grant:DB$ PumpAll | ValidCards$ Creature.ChosenType | NumAtt$ +1 | NumDef$ +2\n\
        Oracle:Creatures of the creature type of your choice get +1/+2 until end of turn.";
    let mut sc = scenario(spell);
    sc.card(A, Hand, "Test Parade");
    let mine = sc.card(A, Battlefield, "Test Kit");
    let theirs = sc.card(B, Battlefield, "Test Many");
    let other = sc.card(B, Battlefield, "Test Dove");
    let mut s = Script::new(sc.build());
    s.cast("Test Parade").pay().pass_all();
    choose(&mut s, A, "Fox");
    assert_eq!(chars(&s.st, mine).power, Some(3));
    assert_eq!(chars(&s.st, theirs).power, Some(2));
    assert_eq!(chars(&s.st, other).power, Some(1));
}

#[test]
fn the_order_of_untap_and_transfer_determines_who_gets_the_trigger() {
    for (desc, controller) in [
        ("Untap this creature and gain control of it.", A),
        ("Gain control of this creature and untap it.", B),
    ] {
        let roamer = format!(
            "Name:Test Wanderer\nManaCost:0\nTypes:Creature Fox\nPT:2/2\n\
            T:Mode$ Phase | Phase$ Upkeep | ValidPlayer$ Player | TriggerZones$ Battlefield | Execute$ Move | TriggerDescription$ Text.\n\
            SVar:Move:DB$ GainControl | Defined$ Self | NewController$ TriggeredPlayer | Untap$ True | SpellDescription$ {desc}\n\
            T:Mode$ Untaps | ValidCard$ Card.Self | TriggerZones$ Battlefield | Execute$ Heal | TriggerDescription$ Text.\n\
            SVar:Heal:DB$ GainLife | Defined$ You | LifeAmount$ 1\nOracle:Text."
        );
        let mut sc = scenario(&roamer);
        let id = sc.card(A, Battlefield, "Test Wanderer");
        sc.tapped(id);
        sc.turn(A, Step::End);
        let mut s = Script::new(sc.build());
        s.pass_all().pass_all();
        assert!(!s.st.object(id).tapped);
        assert_eq!(chars(&s.st, id).controller, B);
        assert_eq!(s.st.stack[0].controller, controller);
        s.pass_all();
        assert_eq!(s.st.player(controller).life, 41);
    }
}
