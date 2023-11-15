using UnityEngine;

public class Tree : MonoBehaviour
{
    public float lifespan = 30f; // Set this as the default lifespan
    public Vector3 minSize = new Vector3(0.1f, 0.1f, 0.1f); // Minimum size of the tree
    public Vector3 maxSize = new Vector3(1f, 1f, 1f); // Maximum size of the tree

    private float age = 0f;

    void Start()
    {
        transform.localScale = minSize; // Start at minimum size
    }

    void Update()
    {
        age += Time.deltaTime;
        
        if (age >= lifespan)
        {
            Destroy(gameObject); // Destroy this tree object
        }
        else
        {
            // Calculate the scale based on the tree's age
            float growthFactor = age / lifespan;
            transform.localScale = Vector3.Lerp(minSize, maxSize, growthFactor);
        }
    }
}