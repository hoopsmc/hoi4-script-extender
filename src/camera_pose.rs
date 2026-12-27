//! Immediate map placement for the build that inlines the state jump.
//! Keep the logical camera, its targets and the rendered view in sync. The
//! inline signature is a layout check. Only the four named methods are called.
use super::{CURRENT, EYE, Host, View, read};
use crate::build_table::Code;

type Method = unsafe extern "system" fn(usize);

const PREVIOUS: usize = 0x674;
const TRANSITION: usize = 0x6b0;
const VIEW: usize = 0x10;
const VIEW_EYE: usize = 0x190;
const VIEW_AIM: usize = 0x19c;
const VIEW_UP: usize = 0x1a8;

impl Host {
    pub(super) fn place(&self, view: View, eye: [f32; 3]) -> Option<()> {
        if !eye.iter().all(|v| v.is_finite()) || self.view() != Some(view) || !self.attached() {
            return None;
        }
        let p = self.places;
        let settings = read::<usize>(self.base + p.settings).filter(|s| *s != 0)?;
        let tilt = read::<f32>(settings.checked_add(0x260)?)?;
        if !(-180.0..=180.0).contains(&tilt) {
            return None;
        }
        let aim = [eye[0], 9.5, eye[2] + tilt * 0.3];
        let camera = view.camera;
        let method = |c: Code| unsafe {
            // All four functions and the field access sites passed intact().
            std::mem::transmute::<usize, Method>(self.base + c.rva)
        };
        // view() checks the full writable camera. The five adjacent vectors
        // are previous eye, eye, aim, target eye and target aim.
        unsafe {
            ((camera + PREVIOUS) as *mut [[f32; 3]; 5]).write_unaligned([eye, eye, aim, eye, aim]);
            ((camera + TRANSITION) as *mut u8).write(0);
            method(p.constrain)(camera);
        }
        let eye = read::<[f32; 3]>(camera + EYE)?;
        let aim = read::<[f32; 3]>(camera + CURRENT)?;
        if !eye.iter().chain(&aim).all(|v| v.is_finite()) {
            return None;
        }
        // Each view setter rebuilds the matrix using the preceding setter's
        // results. The two final operations run on the outer map camera.
        unsafe {
            ((camera + PREVIOUS) as *mut [f32; 3]).write_unaligned(eye);
            let rebuild = method(p.rebuild);
            for (field, xyz) in [(VIEW_AIM, aim), (VIEW_EYE, eye), (VIEW_UP, [0., 1., 0.])] {
                ((camera + field) as *mut [f32; 3]).write_unaligned(xyz);
                rebuild(camera + VIEW);
            }
            method(p.project)(camera);
            method(p.wrap)(camera);
        }
        (self.view() == Some(view)).then_some(())
    }
}
