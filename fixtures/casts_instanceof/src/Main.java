class Parent {}
class Child extends Parent {}

public class Main {
    public static void main(String[] args) {
        Object o = new Child();

        if (o instanceof Parent) {
            System.out.print(1);
        } else {
            System.out.print(0);
        }

        Parent p = (Parent) o;
        if (p instanceof Child) {
            System.out.print(2);
        } else {
            System.out.print(0);
        }

        try {
            String s = (String) o;
            System.out.print(0);
        } catch (ClassCastException ex) {
            System.out.print(3);
        }

        System.out.println("");
    }
}
