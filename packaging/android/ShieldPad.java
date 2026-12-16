package rust.starhive;

import android.view.InputDevice;
import android.view.KeyEvent;
import android.view.MotionEvent;

// Hands the TV remote's and the controller's buttons and sticks to the game
// (src/android.rs). miniquad on its own would pass the buttons on as unknown
// keys and drop the sticks. MainActivity calls handleKey / handleMotion first.
public class ShieldPad {
    public native static void key(int code, int down);
    public native static void axes(float lx, float ly, float rx, float ry, float hx, float hy, float lt, float rt);

    static boolean ours(int code) {
        switch (code) {
            case KeyEvent.KEYCODE_BACK:
            case KeyEvent.KEYCODE_DPAD_UP:
            case KeyEvent.KEYCODE_DPAD_DOWN:
            case KeyEvent.KEYCODE_DPAD_LEFT:
            case KeyEvent.KEYCODE_DPAD_RIGHT:
            case KeyEvent.KEYCODE_DPAD_CENTER:
            case KeyEvent.KEYCODE_MEDIA_PLAY_PAUSE:
                return true;
            default:
                return KeyEvent.isGamepadButton(code);
        }
    }

    public static boolean handleKey(KeyEvent e) {
        int code = e.getKeyCode();
        if (!ours(code)) {
            return false;
        }
        int action = e.getAction();
        if (action == KeyEvent.ACTION_DOWN) {
            // a held button repeats: only the first press counts
            if (e.getRepeatCount() == 0) {
                key(code, 1);
            }
        } else if (action == KeyEvent.ACTION_UP) {
            key(code, 0);
        }
        return true;
    }

    static float axis(MotionEvent e, int a) {
        return e.getAxisValue(a);
    }

    public static boolean handleMotion(MotionEvent e) {
        int src = e.getSource();
        boolean pad = (src & InputDevice.SOURCE_JOYSTICK) == InputDevice.SOURCE_JOYSTICK
            || (src & InputDevice.SOURCE_GAMEPAD) == InputDevice.SOURCE_GAMEPAD;
        if (!pad || e.getAction() != MotionEvent.ACTION_MOVE) {
            return false;
        }
        float lt = Math.max(axis(e, MotionEvent.AXIS_LTRIGGER), axis(e, MotionEvent.AXIS_BRAKE));
        float rt = Math.max(axis(e, MotionEvent.AXIS_RTRIGGER), axis(e, MotionEvent.AXIS_GAS));
        axes(axis(e, MotionEvent.AXIS_X), axis(e, MotionEvent.AXIS_Y),
             axis(e, MotionEvent.AXIS_Z), axis(e, MotionEvent.AXIS_RZ),
             axis(e, MotionEvent.AXIS_HAT_X), axis(e, MotionEvent.AXIS_HAT_Y), lt, rt);
        return true;
    }
}
