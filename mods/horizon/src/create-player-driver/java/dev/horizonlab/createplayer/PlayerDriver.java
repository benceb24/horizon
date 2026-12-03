package dev.horizonlab.createplayer;

import com.google.gson.JsonArray;
import com.google.gson.JsonElement;
import com.google.gson.JsonObject;
import com.google.gson.JsonParser;
import java.io.BufferedReader;
import java.io.IOException;
import java.io.InputStreamReader;
import java.io.OutputStream;
import java.lang.reflect.Field;
import java.net.InetAddress;
import java.net.ServerSocket;
import java.net.Socket;
import java.nio.charset.StandardCharsets;
import java.util.ArrayList;
import java.util.List;
import java.util.Map;
import java.util.TreeMap;
import java.util.concurrent.Callable;
import java.util.concurrent.TimeUnit;
import net.minecraft.client.KeyMapping;
import net.minecraft.client.Minecraft;
import net.minecraft.client.gui.screens.TitleScreen;
import net.minecraft.client.player.LocalPlayer;
import net.minecraft.commands.CommandSource;
import net.minecraft.commands.CommandSourceStack;
import net.minecraft.core.BlockPos;
import net.minecraft.core.registries.BuiltInRegistries;
import net.minecraft.core.registries.Registries;
import net.minecraft.network.chat.Component;
import net.minecraft.server.MinecraftServer;
import net.minecraft.server.level.ServerLevel;
import net.minecraft.server.level.ServerPlayer;
import net.minecraft.world.Difficulty;
import net.minecraft.world.item.ItemStack;
import net.minecraft.world.level.GameRules;
import net.minecraft.world.level.GameType;
import net.minecraft.world.level.LevelSettings;
import net.minecraft.world.level.WorldDataConfiguration;
import net.minecraft.world.level.block.state.BlockState;
import net.minecraft.world.level.block.state.properties.Property;
import net.minecraft.world.level.levelgen.WorldOptions;
import net.minecraft.world.level.levelgen.presets.WorldPresets;
import net.minecraft.world.phys.Vec3;
import net.neoforged.api.distmarker.Dist;
import net.neoforged.fml.common.Mod;

/**
 * Dev-only player driver for tools/create_parity/player.py: the Java half of the Create
 * player-action parity harness. It listens on 127.0.0.1:{@code create.driver.port} for JSON
 * lines and answers each with one JSON line.
 *
 * <p>Player actions go through the client as a player's would: key presses on the client's own
 * key mappings (use, attack, sneak, movement, hotbar keys), which the client's tick turns into
 * {@code startUseItem}/{@code startAttack}/movement input, and the camera turned to a point.
 * Reads (blocks, block entities, entities, inventory, game time) run on the integrated server's
 * thread, so each read is one consistent tick. Commands run there as the player, with their
 * output captured; the harness uses them only for setup and reads. Never shipped.
 */
@Mod(value = "create_player_driver", dist = Dist.CLIENT)
public final class PlayerDriver {
    public PlayerDriver() {
        String port = System.getProperty("create.driver.port");
        if (port == null) return;
        Thread t = new Thread(() -> serve(Integer.parseInt(port)), "create-player-driver");
        t.setDaemon(true);
        t.start();
    }

    private static void serve(int port) {
        try (ServerSocket server = new ServerSocket(port, 4, InetAddress.getByName("127.0.0.1"))) {
            while (true) {
                Socket s = server.accept();
                Thread t = new Thread(() -> connection(s), "create-player-driver-conn");
                t.setDaemon(true);
                t.start();
            }
        } catch (IOException e) {
            e.printStackTrace();
        }
    }

    private static void connection(Socket s) {
        try (s; BufferedReader in = new BufferedReader(new InputStreamReader(s.getInputStream(), StandardCharsets.UTF_8));
             OutputStream out = s.getOutputStream()) {
            String line;
            while ((line = in.readLine()) != null) {
                JsonObject reply;
                try {
                    reply = handle(JsonParser.parseString(line).getAsJsonObject());
                } catch (Throwable e) {
                    reply = new JsonObject();
                    Throwable root = e;
                    while (root.getCause() != null) root = root.getCause();
                    reply.addProperty("error", root.getClass().getSimpleName() + ": " + root.getMessage());
                }
                out.write((reply + "\n").getBytes(StandardCharsets.UTF_8));
                out.flush();
            }
        } catch (IOException ignored) {
        }
    }

    private static <T> T client(Callable<T> task) throws Exception {
        return Minecraft.getInstance().submit(() -> {
            try {
                return task.call();
            } catch (Exception e) {
                throw new RuntimeException(e);
            }
        }).get(60, TimeUnit.SECONDS);
    }

    private static <T> T server(Callable<T> task) throws Exception {
        MinecraftServer server = Minecraft.getInstance().getSingleplayerServer();
        if (server == null) throw new IllegalStateException("no integrated server");
        return server.submit(() -> {
            try {
                return task.call();
            } catch (Exception e) {
                throw new RuntimeException(e);
            }
        }).get(60, TimeUnit.SECONDS);
    }

    private static JsonObject handle(JsonObject req) throws Exception {
        String op = req.get("op").getAsString();
        Minecraft mc = Minecraft.getInstance();
        return switch (op) {
            case "status" -> client(() -> {
                JsonObject o = new JsonObject();
                o.addProperty("screen", mc.screen == null ? null : mc.screen.getClass().getName());
                o.addProperty("title", mc.screen instanceof TitleScreen && mc.getOverlay() == null);
                o.addProperty("overlay", mc.getOverlay() != null);
                o.addProperty("level", mc.level != null);
                o.addProperty("player", mc.player != null);
                o.addProperty("server", mc.getSingleplayerServer() != null);
                if (mc.level != null) o.addProperty("sections_done", mc.levelRenderer.hasRenderedAllSections());
                if (mc.player != null) {
                    LocalPlayer p = mc.player;
                    o.add("pos", vec(p.position()));
                    o.addProperty("yaw", p.getYRot());
                    o.addProperty("pitch", p.getXRot());
                    if (mc.hitResult instanceof net.minecraft.world.phys.BlockHitResult bh
                            && bh.getType() == net.minecraft.world.phys.HitResult.Type.BLOCK) {
                        o.addProperty("hit", bh.getBlockPos().getX() + " " + bh.getBlockPos().getY() + " "
                            + bh.getBlockPos().getZ() + " " + bh.getDirection().getName());
                    } else if (mc.hitResult instanceof net.minecraft.world.phys.EntityHitResult eh) {
                        o.addProperty("hit", "entity " + net.minecraft.world.entity.EntityType.getKey(eh.getEntity().getType()));
                    } else {
                        o.addProperty("hit", "miss");
                    }
                }
                return o;
            });
            case "create_world" -> client(() -> {
                String name = req.get("name").getAsString();
                LevelSettings settings = new LevelSettings(name, GameType.CREATIVE, false, Difficulty.PEACEFUL, true,
                    new GameRules(), WorldDataConfiguration.DEFAULT);
                WorldOptions options = new WorldOptions(req.get("seed").getAsLong(), false, false);
                mc.createWorldOpenFlows().createFreshLevel(name, settings, options,
                    ra -> ra.registryOrThrow(Registries.WORLD_PRESET).getHolderOrThrow(WorldPresets.FLAT).value()
                        .createWorldDimensions(),
                    mc.screen);
                return new JsonObject();
            });
            case "look_at" -> client(() -> {
                LocalPlayer p = mc.player;
                Vec3 eye = p.getEyePosition();
                double dx = req.get("x").getAsDouble() - eye.x, dy = req.get("y").getAsDouble() - eye.y,
                    dz = req.get("z").getAsDouble() - eye.z;
                float yaw = (float) Math.toDegrees(Math.atan2(-dx, dz));
                float pitch = (float) -Math.toDegrees(Math.atan2(dy, Math.sqrt(dx * dx + dz * dz)));
                turn(p, yaw, pitch);
                JsonObject o = new JsonObject();
                o.addProperty("yaw", yaw);
                o.addProperty("pitch", pitch);
                return o;
            });
            case "look" -> client(() -> {
                turn(mc.player, req.get("yaw").getAsFloat(), req.get("pitch").getAsFloat());
                return new JsonObject();
            });
            case "key" -> client(() -> {
                KeyMapping key = key(mc, req.get("key").getAsString());
                switch (req.get("action").getAsString()) {
                    case "down" -> key.setDown(true);
                    case "up" -> key.setDown(false);
                    case "click" -> click(key);
                    default -> throw new IllegalArgumentException("action: down, up or click");
                }
                return new JsonObject();
            });
            case "release" -> client(() -> {
                KeyMapping.releaseAll();
                return new JsonObject();
            });
            case "escape" -> client(() -> {
                if (mc.player != null && mc.screen != null) mc.player.closeContainer();
                mc.setScreen(null);
                return new JsonObject();
            });
            case "gametime" -> server(() -> {
                JsonObject o = new JsonObject();
                o.addProperty("time", mc.getSingleplayerServer().overworld().getGameTime());
                return o;
            });
            case "commands" -> server(() -> {
                JsonObject o = new JsonObject();
                JsonArray outs = new JsonArray();
                for (JsonElement c : req.getAsJsonArray("cmds")) outs.add(command(c.getAsString()));
                o.add("outs", outs);
                o.addProperty("time", mc.getSingleplayerServer().overworld().getGameTime());
                return o;
            });
            case "snapshot" -> server(() -> snapshot(mc.getSingleplayerServer(), req));
            default -> throw new IllegalArgumentException("unknown op " + op);
        };
    }

    private static void turn(LocalPlayer p, float yaw, float pitch) {
        p.setYRot(yaw);
        p.setXRot(pitch);
        p.setYHeadRot(yaw);
        p.yRotO = yaw;
        p.xRotO = pitch;
    }

    private static KeyMapping key(Minecraft mc, String name) {
        var o = mc.options;
        return switch (name) {
            case "use" -> o.keyUse;
            case "attack" -> o.keyAttack;
            case "sneak" -> o.keyShift;
            case "forward" -> o.keyUp;
            case "back" -> o.keyDown;
            case "left" -> o.keyLeft;
            case "right" -> o.keyRight;
            case "jump" -> o.keyJump;
            case "sprint" -> o.keySprint;
            case "drop" -> o.keyDrop;
            case "pick" -> o.keyPickItem;
            case "swap" -> o.keySwapOffhand;
            case "inventory" -> o.keyInventory;
            default -> {
                if (name.startsWith("hotbar.")) yield o.keyHotbarSlots[Integer.parseInt(name.substring(7))];
                throw new IllegalArgumentException("unknown key " + name);
            }
        };
    }

    private static Field clickCount;

    /** One press: what a key or mouse button event does to its mapping ({@code KeyMapping.click}). */
    private static void click(KeyMapping key) throws ReflectiveOperationException {
        if (clickCount == null) {
            clickCount = KeyMapping.class.getDeclaredField("clickCount");
            clickCount.setAccessible(true);
        }
        clickCount.setInt(key, clickCount.getInt(key) + 1);
    }

    private static String command(String cmd) {
        MinecraftServer server = Minecraft.getInstance().getSingleplayerServer();
        List<String> lines = new ArrayList<>();
        CommandSource sink = new CommandSource() {
            @Override public void sendSystemMessage(Component c) { lines.add(c.getString()); }
            @Override public boolean acceptsSuccess() { return true; }
            @Override public boolean acceptsFailure() { return true; }
            @Override public boolean shouldInformAdmins() { return false; }
        };
        List<ServerPlayer> players = server.getPlayerList().getPlayers();
        CommandSourceStack source = (players.isEmpty() ? server.createCommandSourceStack()
            : players.get(0).createCommandSourceStack()).withSource(sink).withPermission(4);
        server.getCommands().performPrefixedCommand(source, cmd.startsWith("/") ? cmd.substring(1) : cmd);
        return String.join("\n", lines);
    }

    private static JsonObject snapshot(MinecraftServer server, JsonObject req) {
        ServerLevel level = server.overworld();
        JsonObject o = new JsonObject();
        o.addProperty("time", level.getGameTime());
        if (req.has("box")) {
            JsonArray b = req.getAsJsonArray("box");
            JsonArray blocks = new JsonArray();
            int x1 = Math.min(b.get(0).getAsInt(), b.get(3).getAsInt()), x2 = Math.max(b.get(0).getAsInt(), b.get(3).getAsInt());
            int y1 = Math.min(b.get(1).getAsInt(), b.get(4).getAsInt()), y2 = Math.max(b.get(1).getAsInt(), b.get(4).getAsInt());
            int z1 = Math.min(b.get(2).getAsInt(), b.get(5).getAsInt()), z2 = Math.max(b.get(2).getAsInt(), b.get(5).getAsInt());
            for (int y = y1; y <= y2; y++)
                for (int z = z1; z <= z2; z++)
                    for (int x = x1; x <= x2; x++) {
                        BlockState s = level.getBlockState(new BlockPos(x, y, z));
                        if (s.isAir()) continue;
                        JsonArray e = new JsonArray();
                        e.add(x);
                        e.add(y);
                        e.add(z);
                        e.add(state(s));
                        blocks.add(e);
                    }
            o.add("blocks", blocks);
        }
        if (req.has("cmds")) {
            JsonArray outs = new JsonArray();
            for (JsonElement c : req.getAsJsonArray("cmds")) outs.add(command(c.getAsString()));
            o.add("outs", outs);
        }
        if (req.has("inventory")) {
            List<ServerPlayer> players = server.getPlayerList().getPlayers();
            if (!players.isEmpty()) {
                ServerPlayer p = players.get(0);
                JsonObject inv = new JsonObject();
                var items = p.getInventory().items;
                for (int i = 0; i < items.size(); i++) if (!items.get(i).isEmpty()) inv.add(String.valueOf(i), stack(items.get(i)));
                ItemStack off = p.getInventory().offhand.get(0);
                if (!off.isEmpty()) inv.add("offhand", stack(off));
                ItemStack carried = p.containerMenu.getCarried();
                if (!carried.isEmpty()) inv.add("cursor", stack(carried));
                o.add("inventory", inv);
                o.addProperty("selected", p.getInventory().selected);
                o.add("player", vec(p.position()));
            }
        }
        return o;
    }

    private static JsonArray stack(ItemStack s) {
        JsonArray a = new JsonArray();
        a.add(BuiltInRegistries.ITEM.getKey(s.getItem()).toString());
        a.add(s.getCount());
        return a;
    }

    @SuppressWarnings({"rawtypes", "unchecked"})
    private static String state(BlockState s) {
        StringBuilder b = new StringBuilder(BuiltInRegistries.BLOCK.getKey(s.getBlock()).toString());
        Map<String, String> props = new TreeMap<>();
        for (Map.Entry<Property<?>, Comparable<?>> e : s.getValues().entrySet()) {
            Property p = e.getKey();
            props.put(p.getName(), p.getName((Comparable) e.getValue()));
        }
        if (!props.isEmpty()) {
            b.append('[');
            boolean first = true;
            for (var e : props.entrySet()) {
                if (!first) b.append(',');
                first = false;
                b.append(e.getKey()).append('=').append(e.getValue());
            }
            b.append(']');
        }
        return b.toString();
    }

    private static JsonArray vec(Vec3 v) {
        JsonArray a = new JsonArray();
        a.add(v.x);
        a.add(v.y);
        a.add(v.z);
        return a;
    }
}
