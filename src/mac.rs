//! O que é só do Mac: o "Encerrar" do Dock (e o desligar do computador) também
//! pergunta antes de perder algo. O gpui não oferece isso, então entra direto na
//! classe que ele registra. A força do desfoque também é daqui.

use std::{
    cell::RefCell,
    ffi::{CStr, c_int, c_void},
};

use gpui::Window;
use latty_base::mascot::Mood;
use objc2::{
    class,
    ffi::class_addMethod,
    msg_send,
    runtime::{AnyClass, AnyObject, Imp, Sel},
    sel,
};
use raw_window_handle::{HasWindowHandle, RawWindowHandle};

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

/// O desfoque mais forte, em pontos. Metade disso é parecido com o do gpui.
const MAX_BLUR: f32 = 60.0;

type Connection = unsafe extern "C" fn() -> *mut c_void;
type SetBlur = unsafe extern "C" fn(*mut c_void, isize, c_int) -> c_int;

/// As funções do macOS que embaçam atrás de uma janela. A Apple não as documenta
/// (outros terminais também usam), então são procuradas na hora: se um dia sumirem,
/// o latty continua abrindo.
fn blur_functions() -> Option<(Connection, SetBlur)> {
    // SAFETY: os nomes terminam em zero, e as assinaturas são as que o Ghostty usa
    unsafe {
        let find = |name: &CStr| libc::dlsym(libc::RTLD_DEFAULT, name.as_ptr());
        let connection = find(c"CGSDefaultConnectionForThread");
        let set = find(c"CGSSetWindowBackgroundBlurRadius");
        (!connection.is_null() && !set.is_null()).then(|| {
            (
                std::mem::transmute::<*mut c_void, Connection>(connection),
                std::mem::transmute::<*mut c_void, SetBlur>(set),
            )
        })
    }
}

/// Embaça o que está atrás da janela, de 0 a 100. Devolve se deu certo.
pub fn blur(window: &Window, amount: f32) -> bool {
    let Ok(handle) = HasWindowHandle::window_handle(window) else {
        return false;
    };
    let RawWindowHandle::AppKit(handle) = handle.as_raw() else {
        return false;
    };
    let Some((connection, set)) = blur_functions() else {
        return false;
    };
    let radius = (amount / 100.0 * MAX_BLUR).round() as c_int;
    // SAFETY: a `NSView` é a da janela que recebemos, viva durante a chamada, e
    // estamos na thread principal, a única que tem uma `Window`
    unsafe {
        let view: *mut AnyObject = handle.ns_view.as_ptr().cast();
        let native: *mut AnyObject = msg_send![view, window];
        if native.is_null() {
            return false;
        }
        let number: isize = msg_send![native, windowNumber];
        number > 0 && set(connection(), number, radius) == 0
    }
}

/// Troca o desenho do latty no Dock, só enquanto o app está aberto: ao sair, volta o do `latty.app`.
pub fn dock_icon(mood: Mood) {
    let png: &[u8] = match mood {
        Mood::Asleep | Mood::Blinking => include_bytes!("../assets/logo/latty-icone-dormindo.png"),
        Mood::Awake => include_bytes!("../assets/logo/latty-icone.png"),
        Mood::Angry => include_bytes!("../assets/logo/latty-icone-bravo.png"),
        Mood::Startled => include_bytes!("../assets/logo/latty-icone-susto.png"),
    };
    // SAFETY: só é chamado na thread principal, onde o gpui roda tudo. O `NSData` copia os bytes, o
    // Dock segura a imagem que recebe, e nós soltamos a nossa.
    unsafe {
        let data: *mut AnyObject = msg_send![class!(NSData), dataWithBytes: png.as_ptr().cast::<c_void>(), length: png.len()];
        let image: *mut AnyObject = msg_send![class!(NSImage), alloc];
        let image: *mut AnyObject = msg_send![image, initWithData: data];
        if image.is_null() {
            return;
        }
        let app: *mut AnyObject = msg_send![class!(NSApplication), sharedApplication];
        let _: () = msg_send![app, setApplicationIconImage: image];
        objc2::ffi::objc_release(image);
    }
}

#[cfg(test)]
mod tests {
    #[test]
    fn o_mac_ainda_sabe_desfocar() {
        // se falhar, o desfoque voltou a ter uma força só
        assert!(super::blur_functions().is_some());
    }

    #[test]
    fn a_classe_do_gpui_ainda_existe() {
        // se falhar depois de atualizar o gpui, o Dock voltou a sair sem perguntar
        assert!(super::install());
    }
}
