package dev.syna.host;

import android.app.Activity;
import android.graphics.Bitmap;
import android.graphics.Canvas;
import android.view.Choreographer;
import android.view.MotionEvent;
import android.view.View;

public final class SynaView extends View implements Choreographer.FrameCallback {
    private static native long create();
    private static native void active(long id, boolean active);
    private static native void touch(long id, int phase, float x, float y);
    private static native int tick(long id, int width, int height, float scale, java.nio.ByteBuffer pixels);
    private static native void presented(long id);
    private static native void close(long id);

    private final Activity owner;
    private final Choreographer clock = Choreographer.getInstance();
    private long id;
    private boolean running;
    private Bitmap bitmap;
    private java.nio.ByteBuffer pixels;
    private int primary = -1;

    public SynaView(Activity activity) {
        super(activity);
        owner = activity;
        id = create();
    }

    public void setActive(boolean enabled) {
        if (id == 0 || running == enabled) return;
        running = enabled;
        active(id, enabled);
        if (enabled) {
            clock.postFrameCallback(this);
        } else {
            primary = -1;
            clock.removeFrameCallback(this);
        }
    }

    public void dispose() {
        setActive(false);
        close(id);
        id = 0;
    }

    @Override protected void onSizeChanged(int width, int height, int oldWidth, int oldHeight) {
        bitmap = null;
        pixels = null;
        if (width <= 0 || height <= 0) return;
        if ((long) width * height > 4096 * 4096 || width > 65535 || height > 65535) {
            android.util.Log.e("Syna", "Surface exceeds CPU buffer limit");
            return;
        }
        bitmap = Bitmap.createBitmap(width, height, Bitmap.Config.ARGB_8888);
        pixels = java.nio.ByteBuffer.allocateDirect(bitmap.getByteCount());
    }

    @Override public void doFrame(long frameTimeNanos) {
        if (!running) return;
        if (bitmap != null) {
            int status = tick(id, getWidth(), getHeight(), getResources().getDisplayMetrics().density, pixels);
            if (status == 1) {
                pixels.rewind();
                bitmap.copyPixelsFromBuffer(pixels);
                invalidate();
                presented(id);
            } else if (status != 0) {
                if (status < 0) android.util.Log.e("Syna", "CPU frame rejected");
                setActive(false);
                owner.finish();
                return;
            }
        }
        clock.postFrameCallback(this);
    }

    @Override protected void onDraw(Canvas canvas) {
        if (bitmap != null) canvas.drawBitmap(bitmap, 0, 0, null);
    }

    @Override public boolean onTouchEvent(MotionEvent event) {
        if (!running) return false;
        int phase = event.getActionMasked();
        if (phase == MotionEvent.ACTION_DOWN) primary = event.getPointerId(0);
        if (phase == MotionEvent.ACTION_POINTER_DOWN || primary < 0) return true;
        if (phase == MotionEvent.ACTION_POINTER_UP) {
            if (event.getPointerId(event.getActionIndex()) != primary) return true;
            phase = MotionEvent.ACTION_UP;
        }
        int index = event.findPointerIndex(primary);
        float density = getResources().getDisplayMetrics().density;
        if (index < 0 || phase == MotionEvent.ACTION_CANCEL) {
            touch(id, MotionEvent.ACTION_CANCEL, 0, 0);
            primary = -1;
        } else {
            touch(id, phase, event.getX(index) / density, event.getY(index) / density);
            if (phase == MotionEvent.ACTION_UP) primary = -1;
        }
        return true;
    }
}
