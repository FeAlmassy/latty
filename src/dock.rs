//! O latty no Dock: dorme enquanto nada acontece, e acorda quando o app chama a pessoa.
//! Só se mexe por um instante, para não gastar bateria. Nos testes, e no Linux, não há Dock.

use std::time::Duration;

use gpui::{App, Global};
use latty_base::mascot::Mood;

/// De quanto em quanto tempo o desenho muda, e quantos sustos ele leva.
const BEAT: Duration = Duration::from_millis(350);
const JUMPS: usize = 4;
/// Quanto tempo fica acordado depois que a pessoa vem ver.
const NAP: Duration = Duration::from_secs(3);

pub struct Dock {
    show: Box<dyn Fn(Mood)>,
    mood: Mood,
    /// Muda a cada pedido: o que estava em andamento para.
    turn: usize,
}

impl Global for Dock {}

/// `show`: troca o desenho de verdade.
pub fn start(show: impl Fn(Mood) + 'static, cx: &mut App) {
    show(Mood::Asleep);
    cx.set_global(Dock {
        show: Box::new(show),
        mood: Mood::Asleep,
        turn: 0,
    });
}

/// Algo terminou, ou alguém espera a pessoa.
pub fn wake(cx: &mut App) {
    let jump = [(Mood::Startled, BEAT), (Mood::Awake, BEAT)];
    play(jump.repeat(JUMPS), cx);
}

/// A pessoa veio ver: daqui a pouco, dorme de novo.
pub fn calm(cx: &mut App) {
    if cx
        .try_global::<Dock>()
        .is_some_and(|d| d.mood != Mood::Asleep)
    {
        play(vec![(Mood::Awake, NAP), (Mood::Asleep, Duration::ZERO)], cx);
    }
}

/// Mostra cada desenho pelo tempo dele. O último fica.
fn play(moods: Vec<(Mood, Duration)>, cx: &mut App) {
    if !cx.has_global::<Dock>() {
        return;
    }
    let dock = cx.global_mut::<Dock>();
    dock.turn += 1;
    let turn = dock.turn;
    cx.spawn(async move |cx| {
        for (mood, time) in moods {
            let on = cx.update(|cx| {
                let dock = cx.global_mut::<Dock>();
                if dock.turn == turn && dock.mood != mood {
                    dock.mood = mood;
                    (dock.show)(mood);
                }
                dock.turn == turn
            });
            if !on {
                return;
            }
            cx.background_executor().timer(time).await;
        }
    })
    .detach();
}

#[cfg(test)]
mod tests {
    use std::{cell::RefCell, rc::Rc};

    use gpui::TestAppContext;

    use super::*;

    #[gpui::test]
    fn acorda_e_volta_a_dormir(cx: &mut TestAppContext) {
        // sem Dock, não faz nada
        cx.update(wake);
        cx.update(calm);
        let seen = Rc::new(RefCell::new(Vec::new()));
        let log = seen.clone();
        cx.update(|cx| start(move |mood| log.borrow_mut().push(mood), cx));
        let wait = |cx: &mut TestAppContext, time| {
            cx.run_until_parked();
            cx.executor().advance_clock(time);
            cx.run_until_parked();
        };
        // dormindo, ninguém o incomoda
        cx.update(calm);
        wait(cx, NAP * 2);
        assert_eq!(*seen.borrow(), [Mood::Asleep]);
        cx.update(wake);
        for _ in 0..JUMPS * 2 {
            wait(cx, BEAT);
        }
        assert_eq!(seen.borrow().len(), 1 + JUMPS * 2);
        // fica acordado, parado, até a pessoa vir
        wait(cx, NAP * 10);
        assert_eq!(seen.borrow().len(), 1 + JUMPS * 2);
        assert_eq!(seen.borrow().last(), Some(&Mood::Awake));
        cx.update(calm);
        wait(cx, NAP);
        assert_eq!(seen.borrow().last(), Some(&Mood::Asleep));
    }
}
