package dev.syna.host;

import android.app.Activity;
import android.graphics.Insets;
import android.os.Bundle;
import android.view.WindowInsets;
import android.widget.FrameLayout;

public final class SynaActivity extends Activity {
    static { System.loadLibrary("syna_app"); }

    private SynaView surface;

    @Override protected void onCreate(Bundle state) {
        super.onCreate(state);
        surface = new SynaView(this);
        FrameLayout root = new FrameLayout(this);
        root.setOnApplyWindowInsetsListener((view, insets) -> {
            Insets safe = insets.getInsets(WindowInsets.Type.systemBars() | WindowInsets.Type.displayCutout());
            view.setPadding(safe.left, safe.top, safe.right, safe.bottom);
            return insets;
        });
        root.addView(surface);
        setContentView(root);
    }

    @Override protected void onResume() {
        super.onResume();
        surface.setActive(true);
    }

    @Override protected void onPause() {
        surface.setActive(false);
        super.onPause();
    }

    @Override protected void onDestroy() {
        surface.dispose();
        super.onDestroy();
    }
}
