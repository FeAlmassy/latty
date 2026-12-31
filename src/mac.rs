//! O que é só do Mac: o "Encerrar" do Dock (e o desligar do computador) também
//! pergunta antes de perder algo. O gpui não oferece isso, então entra direto na
//! classe que ele registra.

use std::{cell::RefCell, ffi::CStr};

use objc2::{
    ffi::class_addMethod,
    runtime::{AnyClass, AnyObject, Imp, Sel},
    sel,
};

const DELEGATE: &CStr = c"GPUIApplicationDelegate";

type Ask = Box<dyn Fn() -> bool>;

thread_local! {
    static ASK: RefCell<Option<Ask>> = const { RefCell::new(None) };
}

/// 0 = não encerra, 1 = encerra.
extern "C-unwind" fn should_terminate(_: &AnyObject, _: Sel, _: *mut AnyObject) -> usize {
    ASK.with_borrow(|ask| ask.as_ref().is_none_or(|ask| ask())) as usize
}

/// Chame antes de o app começar a rodar: o Mac só olha uma vez o que ele sabe
/// responder. Devolve se deu certo.
pub fn install() -> bool {
    type Method = extern "C-unwind" fn(&AnyObject, Sel, *mut AnyObject) -> usize;
    let Some(class) = AnyClass::get(DELEGATE) else {
        return false;
    };
    // SAFETY: a assinatura é a de `applicationShouldTerminate:` (devolve um
    // inteiro sem sinal, recebe um objeto), descrita em "Q@:@"
    unsafe {
        class_addMethod(
            (class as *const AnyClass).cast_mut(),
            sel!(applicationShouldTerminate:),
            std::mem::transmute::<Method, Imp>(should_terminate),
            c"Q@:@".as_ptr(),
        )
        .as_bool()
    }
}

/// Quem responde se pode encerrar.
pub fn on_quit(ask: impl Fn() -> bool + 'static) {
    ASK.set(Some(Box::new(ask)));
}

#[cfg(test)]
mod tests {
    #[test]
    fn a_classe_do_gpui_ainda_existe() {
        // se falhar depois de atualizar o gpui, o Dock voltou a sair sem perguntar
        assert!(super::install());
    }
}
