package pl.whispy.start;

import net.minecraft.client.Minecraft;
import net.minecraft.client.gui.screens.Screen;

public final class Screens {
    private Screens() {}

    public static void open(Screen screen) {
        Minecraft.getInstance().gui.setScreen(screen);
    }

    static Screen current() {
        return Minecraft.getInstance().gui.screen();
    }
}
