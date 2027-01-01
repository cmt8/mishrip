//! D-875. The caster, the damage source and the trigger can have three different players.
use engine_core::{
    ChoiceKind, Event, GameConfig, ObjectId, OptionDesc, PlayerId, Response,
    client::{EventView, Seat},
    player_view, seat_view,
    testing::Scenario,
    turn::Step,
    zones::Zone::{Battlefield, Graveyard, Hand, Library},
};
use harness::{forge_test_blockers, forge_test_catalog, load_json, save_json, script::Script};

const A: PlayerId = PlayerId(0);
const B: PlayerId = PlayerId(1);
const C: PlayerId = PlayerId(2);
const INDEX: &str = "Name:Test Archive Bell\nManaCost:2\nTypes:Artifact\n\
 T:Mode$ DamageDone | ValidSource$ Creature | ValidTarget$ Opponent | CombatDamage$ True | TriggerZones$ Battlefield | Execute$ Borrow\n\
 SVar:Borrow:DB$ Dig | Defined$ TriggeredTarget | DigNum$ 1 | ChangeNum$ All | ForceReveal$ TriggeredSourceController | DefinedExiler$ TriggeredSourceController | DestinationZone$ Exile | ExileFaceDown$ True | RememberChanged$ True | SubAbility$ Lend\n\
 SVar:Lend:DB$ Effect | RememberObjects$ RememberedCard | Duration$ Permanent | ForgetOnMoved$ Exile | EffectOwner$ TriggeredSourceController | StaticAbilities$ Permit | SubAbility$ Clear\n\
 SVar:Permit:Mode$ Continuous | MayPlay$ True | MayLookAt$ You | MayPlayIgnoreType$ True | Affected$ Card.IsRemembered | AffectedZone$ Exile\n\
 SVar:Clear:DB$ Cleanup | ClearRemembered$ True\nOracle:Text.";
const REWARD: &str = "Name:Test Tin Clerk\nManaCost:2\nTypes:Artifact\n\
 T:Mode$ SpellCast | ValidCard$ Card | ValidSAonCard$ Spell.YouDontOwn | ValidActivatingPlayer$ Player | TriggerZones$ Battlefield | Execute$ Prize\n\
 SVar:Prize:DB$ Token | TokenScript$ test_index_token | TokenOwner$ TriggeredActivator\nOracle:Text.";
const ONCE: &str = "Name:Test Ring File\nManaCost:1\nTypes:Enchantment\n\
 T:Mode$ DamageDoneOnce | ValidSource$ Creature.YouCtrl | ValidTarget$ Player | CombatDamage$ True | TriggerZones$ Battlefield | Execute$ Prize\n\
 SVar:Prize:DB$ Token | TokenScript$ test_index_token | SubAbility$ Borrow\n\
 SVar:Borrow:DB$ Dig | Defined$ TriggeredTarget | DigNum$ 1 | ChangeNum$ All | WithMayLook$ True | DestinationZone$ Exile | ExileFaceDown$ True | RememberChanged$ True | SubAbility$ Lend\n\
 SVar:Lend:DB$ Effect | RememberObjects$ RememberedCard | Duration$ Permanent | ForgetOnMoved$ Exile | StaticAbilities$ Permit | SubAbility$ Clear\n\
 SVar:Permit:Mode$ Continuous | MayPlay$ True | Affected$ Card.IsRemembered+nonLand | AffectedZone$ Exile\n\
 SVar:Clear:DB$ Cleanup | ClearRemembered$ True\nOracle:Text.";
const TOKEN: &str = "Name:Test Index Token\nManaCost:no cost\nTypes:Artifact\nOracle:";
const FLYER: &str =
    "Name:Test Ink Bird\nManaCost:U\nTypes:Creature Bird\nPT:1/1\nK:Flying\nOracle:Flying";
const FEE: &str =
    "Name:Test Ink Flask\nManaCost:C\nTypes:Instant\nA:SP$ GainLife | LifeAmount$ 2\nOracle:Text.";
const KILL: &str = "Name:Test Ink Wash\nManaCost:0\nTypes:Instant\nA:SP$ Destroy | ValidTgts$ Creature\nOracle:Text.";
const TAKE: &str = "Name:Test Ink Lease\nManaCost:0\nTypes:Instant\nA:SP$ GainControl | ValidTgts$ Creature\nOracle:Text.";
const COPY: &str = "Name:Test Ink Print\nManaCost:0\nTypes:Instant\nA:SP$ CopySpellAbility | ValidTgts$ Instant,Sorcery | TargetType$ Spell\nOracle:Text.";

fn scene(reward: &str) -> Scenario {
    let mut sc = Scenario::new(
        GameConfig::commander(3),
        forge_test_catalog(
            &[INDEX, reward, ONCE, FLYER, FEE, KILL, TAKE, COPY],
            &[("test_index_token", TOKEN)],
        ),
        875,
    );
    for p in [A, B, C] {
        sc.library(p, "Forest", 8);
    }
    sc.turn(A, Step::BeginningOfCombat);
    sc
}
fn hit(s: &mut Script) {
    for _ in 0..50 {
        match s.kind() {
            ChoiceKind::DeclareAttackers => s.pick("attack B", |_, o| {
                matches!(o, OptionDesc::Attack { defender: B, .. })
            }),
            ChoiceKind::DeclareBlockers => s.respond(Response::Pick(vec![])),
            ChoiceKind::Priority if s.st.stack.is_empty() => s.pass(),
            ChoiceKind::Priority => return,
            k => panic!("unexpected {k:?}"),
        };
    }
    panic!("no trigger");
}
fn cast(s: &mut Script, id: ObjectId) {
    s.pick("cast the hidden result", |_, o| {
        *o == OptionDesc::CastSpell { card: id }
    })
    .pay();
}

#[test]
fn cr_608_2h_only_the_damage_sources_controller_gets_information_even_after_departure() {
    for (steal, remove) in [(false, false), (false, true), (true, false), (true, true)] {
        let mut sc = scene(REWARD);
        let bird = sc.card(A, Battlefield, "Test Ink Bird");
        sc.card(C, Battlefield, "Test Archive Bell");
        sc.cards(C, Hand, &["Test Ink Lease", "Test Ink Wash"]);
        let id = sc.card(B, Library, "Test Ink Flask");
        let initial = sc.build();
        let expected = initial.object(id).card;
        let mut s = Script::new(initial.clone());
        hit(&mut s);
        assert_eq!(s.st.stack[0].controller, C);
        if steal {
            s.pass()
                .pass()
                .cast("Test Ink Lease")
                .target_object(bird)
                .pass_all();
        }
        if remove {
            s.pass()
                .pass()
                .cast("Test Ink Wash")
                .target_object(bird)
                .pass_all();
        }
        let mut saved = Script::new(load_json(&save_json(&s.st)).unwrap());
        s.pass_all();
        saved.pass_all();
        assert_eq!(save_json(&s.st), save_json(&saved.st));
        let beneficiary = if steal { C } else { A };
        for seat in [
            Seat::Player(A),
            Seat::Player(B),
            Seat::Player(C),
            Seat::Spectator,
        ] {
            let visible = seat == Seat::Player(beneficiary);
            let view = seat_view(&s.st, seat);
            assert_eq!(view.exile[0].underneath, visible.then_some(expected));
            let events = EventView::new(&initial, seat).redact(&s.events);
            assert_eq!(
                events
                    .iter()
                    .any(|e| matches!(e,Event::Identified{card,..} if *card==expected)),
                visible
            );
        }
    }
}

#[test]
fn cr_601_2i_a_foreign_spell_rewards_its_caster_and_a_copy_on_the_stack_does_not() {
    let mut sc = scene(REWARD);
    sc.cards(A, Battlefield, &["Test Ink Bird", "Forest"]);
    sc.card(A, Hand, "Test Ink Print");
    sc.cards(C, Battlefield, &["Test Archive Bell", "Test Tin Clerk"]);
    sc.card(B, Library, "Test Ink Flask");
    let mut s = Script::new(sc.build());
    hit(&mut s);
    s.pass_all();
    let exiled = s.st.zones.exile[0];
    cast(&mut s, exiled);
    assert_eq!(s.st.stack.len(), 2);
    assert_eq!(s.st.stack[1].controller, C);
    s.pass_all();
    assert!(s.find(A, Battlefield, "Test Index Token").is_some());
    assert!(s.find(C, Battlefield, "Test Index Token").is_none());
    s.cast("Test Ink Print").target("Test Ink Flask").pass_all();
    assert_eq!(s.st.stack.len(), 2);
    s.pass_all().pass_all();
    assert_eq!(s.st.player(A).life, 44);
    assert!(s.find(B, Graveyard, "Test Ink Flask").is_some());
    assert_eq!(
        s.st.zones
            .battlefield
            .iter()
            .filter(|id| s.name(**id) == "Test Index Token")
            .count(),
        1
    );
}

#[test]
fn cr_603_2c_a_group_yields_one_token_and_one_cast_permission_without_free_color_conversion() {
    for top in ["Forest", "Test Ink Flask"] {
        let mut sc = scene(REWARD);
        sc.cards(
            A,
            Battlefield,
            &["Test Ink Bird", "Test Ink Bird", "Test Ring File", "Forest"],
        );
        sc.card(B, Library, top);
        let mut s = Script::new(sc.build());
        hit(&mut s);
        assert_eq!(s.st.player(B).life, 38);
        assert_eq!(s.st.stack.len(), 1);
        s.pass_all();
        assert_eq!(s.st.zones.exile.len(), 1);
        assert!(s.find(A, Battlefield, "Test Index Token").is_some());
        assert!(player_view(&s.st, A).exile[0].underneath.is_some());
        assert_eq!(player_view(&s.st, B).exile[0].underneath, None);
        let id = s.st.zones.exile[0];
        assert!(!s.has(|_, o| *o == OptionDesc::CastSpell { card: id }));
        for _ in 0..20 {
            if s.st.turn.step == Step::PostcombatMain {
                break;
            }
            s.pass();
        }
        assert_eq!(s.st.turn.step, Step::PostcombatMain);
        assert!(!s.has(|_, o| *o == OptionDesc::PlayLand { card: id }));
    }
}

#[test]
fn cr_108_3_a_filter_relative_to_you_only_rewards_your_cast() {
    let own = REWARD.replace(
        "Card | ValidSAonCard$ Spell.YouDontOwn | ValidActivatingPlayer$ Player",
        "Card.YouDontOwn | ValidActivatingPlayer$ You",
    );
    for holder in [A, C] {
        let mut sc = scene(&own);
        sc.cards(A, Battlefield, &["Test Ink Bird", "Forest"]);
        sc.card(C, Battlefield, "Test Archive Bell");
        sc.card(holder, Battlefield, "Test Tin Clerk");
        sc.card(B, Library, "Test Ink Flask");
        let mut s = Script::new(sc.build());
        hit(&mut s);
        s.pass_all();
        let id = s.st.zones.exile[0];
        cast(&mut s, id);
        assert_eq!(s.st.stack.len(), 1 + usize::from(holder == A));
    }
}

#[test]
fn incomplete_or_inconsistent_sources_and_ownership_filters_are_rejected() {
    assert!(forge_test_blockers(INDEX).is_empty());
    for bad in [
        INDEX.replace("DamageDone", "DamageDoneOnce"),
        INDEX.replace("CombatDamage$ True", "CombatDamage$ False"),
        INDEX.replace("EffectOwner$ TriggeredSourceController", "EffectOwner$ You"),
        INDEX.replace(
            "DefinedExiler$ TriggeredSourceController",
            "DefinedExiler$ You",
        ),
        INDEX.replace(
            "ForceReveal$ TriggeredSourceController",
            "ForceReveal$ Player",
        ),
        INDEX.replace("RememberedCard", "Remembered"),
        INDEX.replace("MayLookAt$ You", "MayLookAt$ Player"),
    ] {
        assert!(!forge_test_blockers(&bad).is_empty(), "{bad}");
    }
    let gain = REWARD.replace(
        "Token | TokenScript$ test_index_token | TokenOwner$ TriggeredActivator",
        "GainLife | LifeAmount$ 1",
    );
    assert!(forge_test_blockers(&gain).is_empty());
    for bad in [
        gain.replace(
            "ValidSAonCard$ Spell.YouDontOwn",
            "ValidSAonCard$ Spell.YouOwn",
        ),
        gain.replace("ValidCard$ Card", "ValidCard$ Creature"),
        gain.replace(
            "Card | ValidSAonCard$ Spell.YouDontOwn",
            "Card.YouDontOwn+YouOwn",
        ),
        gain.replace("SpellCast", "SpellCastOrCopy"),
    ] {
        assert!(!forge_test_blockers(&bad).is_empty(), "{bad}");
    }
}

#[test]
fn restricted_mana_can_pay_for_a_borrowed_spell_but_not_your_own_copy_in_hand() {
    const POOL: &str = "Name:Test Visitor Well\nManaCost:2\nTypes:Artifact\n\
    A:AB$ Mana | Cost$ T | Produced$ C | RestrictValid$ Spell.YouDontOwn | SpellDescription$ Text.\nOracle:Text.";
    let mut sc = scene(POOL);
    sc.cards(A, Battlefield, &["Test Ink Bird", "Test Visitor Well"]);
    sc.card(C, Battlefield, "Test Archive Bell");
    let mine = sc.card(A, Hand, "Test Ink Flask");
    sc.card(B, Library, "Test Ink Flask");
    let mut s = Script::new(sc.build());
    let source = s.find(A, Battlefield, "Test Visitor Well").unwrap();
    let text = card_model::describe::rules_text(s.st.card_def(source)).join(" ");
    assert!(
        text.contains("Spend this mana only to cast spells you don't own."),
        "{text}"
    );
    hit(&mut s);
    s.pass_all();
    let id = s.st.zones.exile[0];
    assert!(!s.has(|_, o| *o == OptionDesc::CastSpell { card: mine }));
    cast(&mut s, id);
    s.pass_all();
    assert_eq!(s.find(A, Hand, "Test Ink Flask"), Some(mine));
    assert!(s.find(B, Graveyard, "Test Ink Flask").is_some());
    assert!(
        s.st.object(s.find(A, Battlefield, "Test Visitor Well").unwrap())
            .tapped
    );
}

#[test]
fn a_card_owner_filter_compares_to_the_listener_even_when_another_player_casts() {
    let ability = REWARD
        .replace(
            "Token | TokenScript$ test_index_token | TokenOwner$ TriggeredActivator",
            "GainLife | LifeAmount$ 1",
        )
        .replace("Card | ValidSAonCard$ Spell.YouDontOwn", "Card.YouDontOwn");
    for listener in [A, B, C] {
        let mut sc = scene(&ability);
        sc.cards(A, Battlefield, &["Test Ink Bird", "Forest"]);
        sc.card(C, Battlefield, "Test Archive Bell");
        sc.card(listener, Battlefield, "Test Tin Clerk");
        sc.card(B, Library, "Test Ink Flask");
        let mut s = Script::new(sc.build());
        hit(&mut s);
        s.pass_all();
        let foreign = s.st.zones.exile[0];
        cast(&mut s, foreign);
        // A casts B's card. B alone owns it, while C is neither.
        assert_eq!(s.st.stack.len(), 1 + usize::from(listener != B));
        if listener != B {
            let life = s.st.player(listener).life;
            s.pass_all();
            assert_eq!(s.st.player(listener).life, life + 1);
        }
    }
}

// D-2733. A granted ability has its own beneficiary and duration.
const RAID: &str = "Name:Test Ink Raid\nManaCost:0\nTypes:Sorcery\n\
 A:SP$ AnimateAll | ValidCards$ Creature.YouCtrl | Keywords$ Menace | Triggers$ Hit\n\
 SVar:Hit:Mode$ DamageDone | CombatDamage$ True | ValidTarget$ Player | ValidSource$ Card.Self | TriggerZones$ Battlefield | Execute$ File\n\
 SVar:File:DB$ Dig | Defined$ TriggeredTarget | DigNum$ 1 | ChangeNum$ All | WithMayLook$ True | DestinationZone$ Exile | ExileFaceDown$ True | RememberChanged$ True | SubAbility$ Lend\n\
 SVar:Lend:DB$ Effect | RememberObjects$ Remembered | Duration$ Permanent | ForgetOnMoved$ Exile | StaticAbilities$ Permit | SubAbility$ Clear\n\
 SVar:Permit:Mode$ Continuous | MayPlay$ True | MayPlayIgnoreType$ True | Affected$ Card.IsRemembered | AffectedZone$ Exile\n\
 SVar:Clear:DB$ Cleanup | ClearRemembered$ True\n\
 Oracle:Until end of turn, creatures you control gain menace and \"Whenever this creature deals combat damage to a player, borrow a card. Spend mana as though it were mana of any color to cast that spell.\"";
const DYE: &str =
    "Name:Test Ink Dye\nManaCost:R\nTypes:Instant\nA:SP$ GainLife | LifeAmount$ 3\nOracle:Text.";
const LATE: &str = "Name:Test Ink Cub\nManaCost:0\nTypes:Creature Bear\nPT:1/1\nOracle:Text.";

fn raid(top: &str) -> Script {
    let mut sc = Scenario::new(
        GameConfig::commander(3),
        forge_test_catalog(&[RAID, FLYER, FEE, DYE, KILL, LATE], &[]),
        2733,
    );
    for p in [A, B, C] {
        sc.library(p, "Forest", 8);
    }
    sc.turn(A, Step::PrecombatMain);
    let bird = sc.card(A, Battlefield, "Test Ink Bird");
    sc.card(A, Battlefield, "Forest");
    sc.cards(A, Hand, &["Test Ink Raid", "Test Ink Wash", "Test Ink Cub"]);
    let id = sc.card(B, Library, top);
    let mut s = Script::new(sc.build());
    let expected = s.st.object(id).card;
    s.cast("Test Ink Raid").pay().pass_all();
    s.cast("Test Ink Cub").pay().pass_all();
    let cub = s.find(A, Battlefield, "Test Ink Cub").unwrap();
    for (id, expected) in [(bird, true), (cub, false)] {
        assert_eq!(
            engine_core::layers::chars(&s.st, id).has(card_model::Keyword::Menace),
            expected
        );
    }
    hit(&mut s);
    assert_eq!(s.st.stack.len(), 1);
    s.cast("Test Ink Wash")
        .target_object(bird)
        .pass_all()
        .pass_all();
    assert_eq!(s.st.zones.exile.len(), 1);
    for seat in [
        Seat::Player(A),
        Seat::Player(B),
        Seat::Player(C),
        Seat::Spectator,
    ] {
        assert_eq!(
            seat_view(&s.st, seat).exile[0].underneath,
            (seat == Seat::Player(A)).then_some(expected)
        );
    }
    Script::new(load_json(&save_json(&s.st)).unwrap())
}

#[test]
fn borrowed_card_can_be_cast_later_with_a_different_color_but_colorless_is_distinct() {
    let s = raid("Test Ink Flask");
    assert!(!s.can_cast("Test Ink Flask"));
    let mut s = raid("Test Ink Dye");
    for _ in 0..60 {
        if s.st.turn.active == B && s.st.turn.step == Step::Upkeep && s.who() == A {
            break;
        }
        s.pass();
    }
    assert_eq!(s.st.turn.active, B);
    assert_eq!(s.who(), A);
    let id = s.st.zones.exile[0];
    cast(&mut s, id);
    s.pass_all();
    assert_eq!(s.st.player(A).life, 43);
    assert!(s.find(B, Graveyard, "Test Ink Dye").is_some());
    assert!(
        s.st.object(s.find(A, Battlefield, "Forest").unwrap())
            .tapped
    );
}

#[test]
fn a_granted_combat_exile_does_not_override_land_timing() {
    let mut s = raid("Forest");
    let id = s.st.zones.exile[0];
    let play = OptionDesc::PlayLand { card: id };
    assert!(!s.options().contains(&play));
    for _ in 0..18 {
        if s.st.turn.step == Step::PostcombatMain {
            break;
        }
        s.pass();
    }
    s.pick("play the borrowed land", |_, o| *o == play);
    assert!(s.st.zones.exile.is_empty());
    let land = s.find(B, Battlefield, "Forest").unwrap();
    assert_eq!(s.st.object(land).controller, A);
}

#[test]
fn the_quoted_clause_requires_a_matching_link_and_cannot_supply_a_second_permission() {
    assert!(
        forge_test_blockers(RAID).is_empty(),
        "{:?}",
        forge_test_blockers(RAID)
    );
    for bad in [
        RAID.replace(" | MayPlayIgnoreType$ True", ""),
        RAID.replace("WithMayLook$ True", "WithMayLook$ False"),
        RAID.replace("ForgetOnMoved$ Exile", "ForgetOnMoved$ Library"),
        RAID.replace("Defined$ TriggeredTarget", "Defined$ You"),
        RAID.replace("ValidSource$ Card.Self", "ValidSource$ Creature"),
        format!("{RAID} Spend mana as though it were mana of any color."),
    ] {
        assert!(!forge_test_blockers(&bad).is_empty(), "{bad}");
    }
}

// D-2742. See docs/rules-notes/d2742-enchanted-player-damage.md.
mod aura {
    use super::*;
    use card_model::{CounterKind, Keyword, describe::rules_text};
    use engine_core::layers::chars;
    const AURA: &str = "Name:Test Feast\nManaCost:1\nTypes:Enchantment Aura Curse\nK:Enchant:Player\n\
    S:Mode$ Continuous | Affected$ Creature.attacking EnchantedPlayer | AddKeyword$ Trample | Description$ Text.\n\
    T:Mode$ DamageDone | ValidSource$ Creature | ValidTarget$ Player.EnchantedBy | TriggerZones$ Battlefield | CombatDamage$ True | Execute$ Take | TriggerDescription$ Text.\n\
    SVar:Take:DB$ Dig | Defined$ TriggeredTarget | DigNum$ 1 | ChangeNum$ All | DestinationZone$ Exile | RememberChanged$ True | SubAbility$ Lend\n\
    SVar:Lend:DB$ Effect | EffectOwner$ TriggeredSourceController | Duration$ EndOfTurn | RememberObjects$ Remembered | StaticAbilities$ Play | ForgetOnMoved$ Exile | SubAbility$ Wipe\n\
    SVar:Play:Mode$ Continuous | MayPlay$ True | MayPlayIgnoreColor$ True | Affected$ Card.IsRemembered | AffectedZone$ Exile | Description$ Text.\n\
    SVar:Wipe:DB$ Cleanup | ClearRemembered$ True\nOracle:Creatures attacking enchanted player have trample. Allow the controller to spend mana as though it were mana of any color.";
    const HERO: &str = "Name:Test Ink Hero\nManaCost:2\nTypes:Legendary Planeswalker Ajani\nLoyalty:4\nA:AB$ GainLife | Cost$ AddCounter<1/LOYALTY> | Planeswalker$ True | LifeAmount$ 1 | SpellDescription$ Text.\nOracle:Text.";
    const END: &str = "Name:Test End Feast\nManaCost:0\nTypes:Instant\nA:SP$ Destroy | ValidTgts$ Enchantment\nOracle:Text.";
    fn setup(top: &str) -> (Scenario, ObjectId, ObjectId) {
        let mut sc = Scenario::new(
            GameConfig::commander(3),
            forge_test_catalog(&[AURA, HERO, END, FLYER, TAKE, KILL, DYE, FEE], &[]),
            2742,
        );
        sc.turn(A, Step::BeginningOfCombat);
        for p in [A, B, C] {
            sc.library(p, "Forest", 5);
            sc.card(p, Battlefield, "Forest");
            sc.cards(
                p,
                Hand,
                &["Test Ink Wash", "Test Ink Lease", "Test End Feast"],
            );
        }
        sc.card(B, Library, top);
        let aura = sc.card(C, Battlefield, "Test Feast");
        sc.attach_to_player(aura, B);
        let bird = sc.card(A, Battlefield, "Test Ink Bird");
        (sc, aura, bird)
    }
    fn trigger(s: &mut Script) {
        for _ in 0..45 {
            match s.kind() {
                ChoiceKind::Priority if !s.st.stack.is_empty() => return,
                ChoiceKind::Priority => s.pass(),
                ChoiceKind::DeclareBlockers => s.respond(Response::Pick(vec![])),
                ChoiceKind::OrderTriggers => {
                    s.respond(Response::Order((0..s.options().len()).collect()))
                }
                kind => panic!("{kind:?}"),
            };
        }
        panic!("no combat trigger");
    }
    #[test]
    fn only_attacks_on_the_player_grant_trample_and_each_damage_dealer_gets_a_trigger() {
        let (mut sc, aura, bird) = setup("Test Ink Dye");
        let [other, third, fourth] = sc
            .cards(A, Battlefield, &["Test Ink Bird"; 3])
            .try_into()
            .unwrap();
        let hero = sc.card(B, Battlefield, "Test Ink Hero");
        sc.counters(hero, CounterKind::LOYALTY, 4);
        let mut s = Script::new(sc.build());
        let text = rules_text(s.st.card_def(aura)).join(" ");
        assert!(
            text.contains("attacking enchanted player") && text.contains("creature's controller"),
            "{text}"
        );
        assert!(!chars(&s.st, bird).has(Keyword::Trample));
        s.pass_all();
        for (attacker, defender) in [(bird, B), (other, B), (third, C)] {
            s.pick("attack", |_, o| {
                *o == OptionDesc::Attack { attacker, defender }
            });
        }
        s.pick("walker", |_, o| {
            *o == OptionDesc::AttackPlaneswalker {
                attacker: fourth,
                planeswalker: hero,
            }
        });
        for (id, yes) in [(bird, true), (other, true), (third, false), (fourth, false)] {
            assert_eq!(chars(&s.st, id).has(Keyword::Trample), yes);
        }
        trigger(&mut s);
        assert_eq!(s.st.stack.len(), 2);
        assert!(s.st.stack.iter().all(|item| item.controller == C));
        s.pass_all().pass_all();
        assert_eq!(s.st.zones.exile.len(), 2);
        assert!(
            s.st.zones
                .exile
                .iter()
                .all(|&id| s.st.object(id).owner == B)
        );
        let land = OptionDesc::PlayLand {
            card: s.st.zones.exile[1],
        };
        assert!(!s.options().contains(&land));
        while s.st.turn.step != Step::PostcombatMain {
            s.pass();
        }
        s.pick("borrow land", |_, o| *o == land);
        let card = s.st.zones.exile[0];
        cast(&mut s, card);
        s.pass_all();
        assert_eq!(s.st.player(A).life, 43);
    }
    #[test]
    fn capture_the_controller_at_resolution_using_last_known_information_when_needed() {
        for dies in [true, false] {
            let (sc, aura, bird) = setup("Test Ink Dye");
            let mut s = Script::new(sc.build());
            hit(&mut s);
            s.cast("Test End Feast").target_object(aura).pass_all();
            s.pass()
                .pass()
                .cast("Test Ink Lease")
                .target_object(bird)
                .pass_all();
            assert_eq!(chars(&s.st, bird).controller, C);
            if dies {
                s.cast("Test Ink Wash").target_object(bird).pass_all();
            }
            s.pass_all();
            let card = s.st.zones.exile[0];
            let offered = OptionDesc::CastSpell { card };
            assert!(!s.options().contains(&offered));
            if !dies {
                s.cast("Test Ink Lease").target_object(bird).pass_all();
                assert!(!s.options().contains(&offered));
            }
            s.pass();
            assert!(!s.options().contains(&offered));
            s.pass();
            assert_eq!(s.who(), C);
            let mut saved = Script::new(load_json(&save_json(&s.st)).unwrap());
            cast(&mut saved, card);
            saved.pass_all();
            assert_eq!(saved.st.player(C).life, 43);
        }
    }
    #[test]
    fn colored_mana_cannot_cover_colorless_and_unused_access_ends_at_cleanup() {
        for name in ["Test Ink Flask", "Test Ink Dye"] {
            let (sc, _, _) = setup(name);
            let mut s = Script::new(sc.build());
            hit(&mut s);
            s.pass_all();
            let offer = OptionDesc::CastSpell {
                card: s.st.zones.exile[0],
            };
            assert_eq!(s.options().contains(&offer), name == "Test Ink Dye");
            for _ in 0..35 {
                if s.st.turn.active == B && s.st.turn.step == Step::Upkeep && s.who() == A {
                    break;
                }
                s.pass();
            }
            assert_eq!(
                (s.st.turn.active, s.st.turn.step, s.who()),
                (B, Step::Upkeep, A)
            );
            assert!(!s.options().contains(&offer));
            assert_eq!(s.st.zones.exile.len(), 1);
        }
    }
    #[test]
    fn reject_unsupported_attachment_binding_payment_kind_and_duration() {
        for bad in [
            AURA.replace("Enchant:Player", "Enchant:Creature"),
            AURA.replace("DamageDone |", "DamageDoneOnce |"),
            AURA.replace("CombatDamage$ True", "CombatDamage$ False"),
            AURA.replace("Duration$ EndOfTurn", "Duration$ Permanent"),
            AURA.replace("MayPlayIgnoreColor", "MayPlayIgnoreType"),
            AURA.replace("ForgetOnMoved$ Exile", "ForgetOnMoved$ Graveyard"),
            AURA.replace("DigNum$ 1", "DigNum$ 2"),
        ] {
            assert!(!forge_test_blockers(&bad).is_empty(), "{bad}");
        }
    }
}
